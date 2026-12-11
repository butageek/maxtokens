//! The tray flyout's behaviour, with no Tauri type in sight so it is
//! unit-tested on every host that can build the crate.
//!
//! Three pure halves:
//!
//! * [`Flyout`] — the state machine behind hover-open, leave-close, the
//!   click toggle, Esc and focus loss. Fed by the tray's events, by the
//!   page's "a text field has focus", and above all by the watchdog's poll
//!   ([`Flyout::poll`]): where the cursor really is. Every input returns a
//!   [`Step`]: the [`Action`] to perform now and the timer to arm, if any.
//!   `app.rs` only performs the actions and times the timers.
//! * [`place`], [`fit_height`] and [`physical`] — where the window goes for
//!   the tray icon's rect, the work area of the monitor holding it, the
//!   panel's size and the hidden frame Windows keeps around an undecorated
//!   window with a shadow; and how many physical pixels a CSS px size is
//!   worth when the page must not come out short.
//! * [`Gate`] — the watchdog's switch: its thread parks while the flyout is
//!   hidden and polls every [`POLL`] while it is shown.
//!
//! The rules (AGENTS.md "Flyout rules"): hovering the icon opens the flyout
//! after [`HOVER_OPEN`] *without taking focus*; a flyout that has not the
//! foreground and no field in use closes once the cursor has left both the
//! icon and the panel (its outer rect, frame included) for [`LEAVE_CLOSE`];
//! a click on the icon toggles, and the click-opened flyout takes the
//! foreground and keeps it until Esc, a click outside or the icon is
//! clicked again.
//!
//! Why a watchdog: on Windows the window's own signals have gaps. A
//! no-activate flyout never has focus, so no blur ever says "the user
//! clicked elsewhere". The tray only notices a leave after a *second* move
//! on the icon (tray-icon arms its leave timer on `Move`, not on `Enter`),
//! so a pointer that leaves after one move is never announced — and that
//! is how a flyout stays up for good. And the page cannot see the hidden
//! frame around its client area. The cursor, polled against the two rects,
//! has none of those gaps; the signals are kept only where they are
//! earlier than the poll (a click, Esc, a focus loss closes at once).

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Hovering the tray icon this long opens the flyout (no focus).
pub const HOVER_OPEN: Duration = Duration::from_millis(250);
/// The cursor has been outside both the icon and the panel this long: an
/// unfocused flyout closes (long enough to cross from the icon to the
/// panel, short enough to feel immediate).
pub const LEAVE_CLOSE: Duration = Duration::from_millis(400);
/// How often the watchdog polls the cursor while the flyout is shown. The
/// close comes between [`LEAVE_CLOSE`] and `LEAVE_CLOSE + POLL` after the
/// cursor is gone.
pub const POLL: Duration = Duration::from_millis(150);
/// Panel width, logical (CSS) px — the page lays out for exactly this.
pub const WIDTH: f64 = 356.0;
/// Height bounds, logical px: never less than a header and one line, never
/// more than the work area less [`MARGIN`] top and bottom.
pub const MIN_HEIGHT: f64 = 96.0;
/// Space kept between the panel and the edge of the work area, logical px.
pub const MARGIN: i32 = 8;
/// Space between the panel's bottom edge and the taskbar icon, logical px.
pub const GAP: i32 = 4;

/// A screen rectangle in physical pixels — what `TrayIcon::rect()`,
/// `Monitor::work_area()` and the window's outer rect give.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn center_x(&self) -> i32 {
        self.x + self.w / 2
    }

    pub fn center_y(&self) -> i32 {
        self.y + self.h / 2
    }

    /// Whether a point (physical pixels, e.g. the cursor) is inside.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x)
            && x < f64::from(self.right())
            && y >= f64::from(self.y)
            && y < f64::from(self.bottom())
    }
}

/// The hidden frame Windows keeps around an undecorated window with a
/// shadow: the client area sits this far in from the outer rect
/// (`outer_position − inner_position`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Frame {
    pub left: i32,
    pub top: i32,
}

/// Where the *outer* rect of the window goes (physical pixels) so that its
/// client area (`client` = width, height) hangs over the tray icon: centred
/// on the icon with its bottom edge [`gap`] above the icon, then clamped
/// into the work area — which is all a left/right/top taskbar needs, since
/// the work area stops at the taskbar's edge. Without a known icon (hidden
/// in the overflow area, Explorer restarting) the panel goes to the work
/// area's bottom-right corner, where the tray usually is.
pub fn place(
    icon: Option<Rect>,
    work: Rect,
    client: (i32, i32),
    frame: Frame,
    gap: i32,
) -> (i32, i32) {
    let (w, h) = client;
    let (x, y) = match icon {
        Some(icon) => (icon.center_x() - w / 2, icon.y - gap - h),
        None => (work.right() - MARGIN - w, work.bottom() - gap - h),
    };
    // A client taller than the work area starts at its top and scrolls inside.
    let x = x.clamp(work.x, (work.x + work.w - w).max(work.x));
    let y = y.clamp(work.y, (work.y + work.h - h).max(work.y));
    (x - frame.left, y - frame.top)
}

/// The panel's height in logical px for a page that needs `requested`:
/// at least [`MIN_HEIGHT`], at most the work area (`work_h` physical px on a
/// monitor scaled by `scale`) less [`MARGIN`] top and bottom — past that the
/// page scrolls inside.
pub fn fit_height(requested: f64, work_h: i32, scale: f64) -> f64 {
    let max = (f64::from(work_h) / scale - 2.0 * f64::from(MARGIN)).max(MIN_HEIGHT);
    requested.clamp(MIN_HEIGHT, max)
}

/// A logical (CSS px) size as the client size to ask for, in physical px:
/// rounded *up*, so a fractional scale factor never leaves the page a
/// fraction of a pixel short of what it measured (313 CSS px at 150 % is
/// 469.5 px; a window given 469 shows a scrollbar for the missing third).
pub fn physical(size: (f64, f64), scale: f64) -> (i32, i32) {
    (
        (size.0 * scale).ceil() as i32,
        (size.1 * scale).ceil() as i32,
    )
}

/// A timer the caller must fire through [`Flyout::fired`] after `after`,
/// with `ticket` — a timer fired for an older ticket is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Armed {
    pub after: Duration,
    pub ticket: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Action {
    /// Show the flyout. `focus` only for a click — a hover-open must never
    /// steal focus from the application the user is working in.
    Show {
        focus: bool,
    },
    Hide,
    #[default]
    Nothing,
}

/// What the shell does after an input: the action, and the timer to arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Step {
    pub action: Action,
    pub timer: Option<Armed>,
}

impl Step {
    fn nothing() -> Step {
        Step::default()
    }

    fn show(focus: bool) -> Step {
        Step {
            action: Action::Show { focus },
            timer: None,
        }
    }

    fn hide() -> Step {
        Step {
            action: Action::Hide,
            timer: None,
        }
    }

    fn with(mut self, timer: Armed) -> Step {
        self.timer = Some(timer);
        self
    }
}

/// The flyout's state: whether it is up, whether the user gave it the
/// foreground (then only Esc, a click outside or the icon closes it), where
/// the cursor is, whether a text field has focus, since when the cursor has
/// been away, and the hover-open timer in flight.
#[derive(Debug, Default)]
pub struct Flyout {
    visible: bool,
    focused: bool,
    /// Whether the window has actually been observed with the foreground since
    /// it was shown (via `focus_gained` or a `poll` with `focused == true`).
    /// Distinguishes a real focus loss (Alt-Tab / click outside where tao
    /// missed `Focused(false)` because WebView2 owned focus) from an `open()`
    /// that Windows refused to activate.
    seen_foreground: bool,
    on_icon: bool,
    on_panel: bool,
    editing: bool,
    /// When the watchdog first found the cursor outside both the icon and
    /// the panel of an unfocused flyout; `None` while something holds it up.
    left_at: Option<Instant>,
    /// The hover-open in flight (its ticket).
    hover: Option<u64>,
    tickets: u64,
}

impl Flyout {
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// True once the shown flyout has been observed in the foreground.
    pub fn has_seen_foreground(&self) -> bool {
        self.visible && self.focused && self.seen_foreground
    }

    /// Pointer entered the tray icon: arm the hover-open timer unless the
    /// flyout is already up.
    pub fn tray_enter(&mut self) -> Step {
        self.on_icon = true;
        if self.visible {
            return Step::nothing();
        }
        self.tickets += 1;
        self.hover = Some(self.tickets);
        Step::nothing().with(Armed {
            after: HOVER_OPEN,
            ticket: self.tickets,
        })
    }

    /// Pointer left the tray icon (when the tray says so — it often does
    /// not; the poll is the authority): an armed hover-open is off.
    pub fn tray_leave(&mut self) -> Step {
        self.on_icon = false;
        self.hover = None;
        Step::nothing()
    }

    /// Left-click on the icon: toggles. Shown, it hides — however it was
    /// opened; hidden, it opens with the foreground.
    pub fn tray_click(&mut self) -> Step {
        self.hover = None;
        if self.visible {
            self.hidden();
            Step::hide()
        } else {
            self.visible = true;
            self.focused = true;
            Step::show(true)
        }
    }

    /// The page says a text field has (`editing`) or lost focus: the shell
    /// keeps an unfocused flyout up for a field in use.
    pub fn editing(&mut self, editing: bool) -> Step {
        self.editing = editing;
        Step::nothing()
    }

    /// The watchdog's poll: `cursor` (physical pixels) against the panel's
    /// *outer* rect — the client area plus the hidden frame, which is the
    /// window to the hand even though the page cannot see it — and against
    /// the tray icon's; whether the window has the foreground; the time.
    /// The flyout's clock: an unfocused flyout the cursor has left for
    /// [`LEAVE_CLOSE`] closes; one held up (the foreground, the cursor on
    /// it or on the icon, a field in use) forgets the time. The poll also
    /// corrects what the signals said: a focus loss nobody announced, a
    /// leave the tray never sent.
    pub fn poll(
        &mut self,
        cursor: (f64, f64),
        panel: Rect,
        icon: Option<Rect>,
        focused: bool,
        now: Instant,
    ) -> Step {
        if !self.visible {
            return Step::nothing();
        }
        let lost_foreground = self.focused && self.seen_foreground && !focused;
        self.on_panel = panel.contains(cursor.0, cursor.1);
        self.on_icon = icon.is_some_and(|rect| rect.contains(cursor.0, cursor.1));
        self.focused = focused;
        if focused {
            self.seen_foreground = true;
        }
        if lost_foreground {
            if !self.on_icon {
                self.hidden();
                return Step::hide();
            }
            // Focus went to the tray icon itself (left-click toggle or right-click
            // menu): wait for the tray click instead of fighting it, and stop
            // treating the flyout as foregrounded.
            self.seen_foreground = false;
        }
        if self.kept_up() {
            self.left_at = None;
            return Step::nothing();
        }
        match self.left_at {
            None => {
                self.left_at = Some(now);
                Step::nothing()
            }
            Some(left) if now.saturating_duration_since(left) >= LEAVE_CLOSE => {
                self.hidden();
                Step::hide()
            }
            Some(_) => Step::nothing(),
        }
    }

    /// The window gained the foreground (the user clicked inside): from now
    /// on it stays until dismissed.
    pub fn focus_gained(&mut self) -> Step {
        self.focused = true;
        self.seen_foreground = true;
        self.left_at = None;
        Step::nothing()
    }

    /// The window lost the foreground — a click outside, Alt-Tab. `over_icon`:
    /// the cursor is on the tray icon at that moment, i.e. the click that
    /// took the foreground is the icon's own and its toggle follows; let
    /// that decide.
    pub fn focus_lost(&mut self, over_icon: bool) -> Step {
        self.focused = false;
        self.seen_foreground = false;
        if !self.visible || over_icon {
            return Step::nothing();
        }
        self.hidden();
        Step::hide()
    }

    /// Esc, or anything else that dismisses the flyout.
    pub fn dismiss(&mut self) -> Step {
        if !self.visible {
            return Step::nothing();
        }
        self.hidden();
        Step::hide()
    }

    /// Opened on purpose (tray menu "Open", a second launch, first run):
    /// shown, with the foreground.
    pub fn open(&mut self) -> Step {
        self.hover = None;
        self.visible = true;
        self.focused = true;
        self.left_at = None;
        Step::show(true)
    }

    /// The hover-open timer fired. Acts only if it is the one armed, with
    /// its ticket; `on_icon` is where the shell sees the cursor now — the
    /// open is off if the pointer is gone.
    pub fn fired(&mut self, ticket: u64, on_icon: bool) -> Step {
        if self.hover != Some(ticket) {
            return Step::nothing();
        }
        self.hover = None;
        self.on_icon = on_icon;
        if !self.visible && on_icon {
            self.visible = true;
            return Step::show(false);
        }
        Step::nothing()
    }

    /// The window was hidden behind our back (nothing does that today, but
    /// the state must not drift). The hover-open in flight, if any, stays:
    /// the pointer may well be on the icon.
    pub fn hidden(&mut self) {
        self.visible = false;
        self.focused = false;
        self.seen_foreground = false;
        self.on_panel = false;
        self.editing = false;
        self.left_at = None;
    }

    /// What keeps an unfocused flyout up despite the cursor being gone.
    fn kept_up(&self) -> bool {
        self.focused || self.on_icon || self.on_panel || self.editing
    }
}

/// The watchdog's switch: its thread parks in [`Gate::wait_shown`] while
/// the flyout is hidden — nothing is polled — and is woken the moment it is
/// shown ([`Gate::set`]). One gate, one thread, for the life of the app.
#[derive(Debug, Default)]
pub struct Gate {
    shown: Mutex<bool>,
    wake: Condvar,
}

impl Gate {
    pub fn new() -> Self {
        Self::default()
    }

    /// The flyout is shown (`true`) or hidden.
    pub fn set(&self, shown: bool) {
        let mut guard = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        *guard = shown;
        if shown {
            self.wake.notify_all();
        }
    }

    /// Whether the flyout is currently shown.
    pub fn is_shown(&self) -> bool {
        *self.shown.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Blocks until the flyout is shown.
    pub fn wait_shown(&self) {
        let mut guard = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        while !*guard {
            guard = self.wake.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};

    fn armed(step: Step) -> u64 {
        step.timer.expect("a timer was armed").ticket
    }

    fn shows(step: Step, focus: bool) -> bool {
        step.action == Action::Show { focus }
    }

    fn hides(step: Step) -> bool {
        step.action == Action::Hide
    }

    /// A panel and its icon as the watchdog sees them: the icon in a bottom
    /// taskbar, the panel's outer rect 4 px above it (frame included).
    const PANEL: Rect = Rect {
        x: 1534,
        y: 639,
        w: 356,
        h: 409,
    };
    const ICON: Rect = Rect {
        x: 1700,
        y: 1056,
        w: 24,
        h: 24,
    };
    const ON_PANEL: (f64, f64) = (1700.0, 800.0);
    const ON_ICON: (f64, f64) = (1712.0, 1068.0);
    const ELSEWHERE: (f64, f64) = (100.0, 100.0);

    /// A poll of a flyout without the foreground (a hover-opened one).
    fn poll(f: &mut Flyout, cursor: (f64, f64), now: Instant) -> Step {
        f.poll(cursor, PANEL, Some(ICON), false, now)
    }

    /// A poll that finds the window with the foreground.
    fn poll_focused(f: &mut Flyout, cursor: (f64, f64), now: Instant) -> Step {
        f.poll(cursor, PANEL, Some(ICON), true, now)
    }

    fn hover_open(f: &mut Flyout) {
        let ticket = armed(f.tray_enter());
        assert!(shows(f.fired(ticket, true), false));
    }

    #[test]
    fn hover_opens_after_a_pause_without_focus() {
        let mut f = Flyout::default();
        let ticket = armed(f.tray_enter());
        assert!(shows(f.fired(ticket, true), false), "no focus on hover");
        assert!(f.is_visible());
        assert_eq!(f.fired(ticket, true), Step::nothing(), "once");
    }

    #[test]
    fn leaving_the_icon_before_the_pause_cancels_the_open() {
        let mut f = Flyout::default();
        let ticket = armed(f.tray_enter());
        assert_eq!(f.tray_leave(), Step::nothing(), "hidden: nothing to close");
        assert_eq!(f.fired(ticket, true), Step::nothing(), "the ticket is gone");
        assert!(!f.is_visible());
        // The tray never sent the leave: the shell sees the cursor elsewhere
        // when the timer fires, and nothing opens either.
        let ticket = armed(f.tray_enter());
        assert_eq!(f.fired(ticket, false), Step::nothing());
        assert!(!f.is_visible());
    }

    #[test]
    fn a_hover_opened_flyout_closes_once_the_cursor_left_both_for_the_grace() {
        let mut f = Flyout::default();
        hover_open(&mut f);
        let t0 = Instant::now();
        // On its way from the icon to the panel: nothing to close.
        assert_eq!(poll(&mut f, ON_PANEL, t0), Step::nothing());
        // Gone from both: the clock starts…
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0 + Duration::from_millis(100)),
            Step::nothing()
        );
        // …and runs for the grace, polled meanwhile.
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0 + Duration::from_millis(300)),
            Step::nothing()
        );
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0 + LEAVE_CLOSE),
            Step::nothing(),
            "not yet: 300 → 400"
        );
        assert!(hides(poll(
            &mut f,
            ELSEWHERE,
            t0 + LEAVE_CLOSE + Duration::from_millis(150)
        )));
        assert!(!f.is_visible());
        // Hidden, a poll is nothing.
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0 + Duration::from_secs(5)),
            Step::nothing()
        );
    }

    #[test]
    fn the_frame_ring_and_the_icon_count_as_still_on_it() {
        // The panel's outer rect includes the hidden frame: the page would
        // say "left" while the cursor is on the frame, 8 px outside the
        // client area — the watchdog keeps the flyout up for it.
        let mut f = Flyout::default();
        hover_open(&mut f);
        let t0 = Instant::now();
        assert_eq!(
            poll(&mut f, (1540.0, 1047.0), t0),
            Step::nothing(),
            "the bottom ring"
        );
        assert_eq!(
            poll(&mut f, (1540.0, 1047.0), t0 + Duration::from_secs(2)),
            Step::nothing()
        );
        assert!(f.is_visible());
        // The icon does too, however long.
        assert_eq!(
            poll(&mut f, ON_ICON, t0 + Duration::from_secs(4)),
            Step::nothing()
        );
        assert!(f.is_visible());
        // Outside both (a point just past the ring): the clock starts over.
        assert_eq!(
            poll(&mut f, (1540.0, 1048.5), t0 + Duration::from_secs(5)),
            Step::nothing()
        );
        assert!(hides(poll(
            &mut f,
            (1540.0, 1048.5),
            t0 + Duration::from_secs(5) + LEAVE_CLOSE
        )));
    }

    #[test]
    fn coming_back_resets_the_grace() {
        let mut f = Flyout::default();
        hover_open(&mut f);
        let t0 = Instant::now();
        assert_eq!(poll(&mut f, ELSEWHERE, t0), Step::nothing());
        // Back on the panel before the grace is over: the clock is forgotten…
        assert_eq!(
            poll(&mut f, ON_PANEL, t0 + Duration::from_millis(300)),
            Step::nothing()
        );
        assert_eq!(
            poll(&mut f, ON_PANEL, t0 + Duration::from_millis(600)),
            Step::nothing()
        );
        // …and starts afresh when the cursor is gone again.
        let gone = t0 + Duration::from_millis(600);
        assert_eq!(poll(&mut f, ELSEWHERE, gone), Step::nothing());
        assert_eq!(
            poll(&mut f, ELSEWHERE, gone + Duration::from_millis(399)),
            Step::nothing()
        );
        assert!(hides(poll(
            &mut f,
            ELSEWHERE,
            gone + Duration::from_millis(400)
        )));
    }

    #[test]
    fn a_flyout_with_the_foreground_ignores_the_cursor_and_closes_on_focus_loss() {
        let mut f = Flyout::default();
        hover_open(&mut f);
        // The user clicks inside: the window gains the foreground…
        assert_eq!(f.focus_gained(), Step::nothing());
        // …and the pointer leaving both no longer closes it, however long.
        let t0 = Instant::now();
        assert_eq!(poll_focused(&mut f, ELSEWHERE, t0), Step::nothing());
        assert_eq!(
            poll_focused(&mut f, ELSEWHERE, t0 + Duration::from_secs(60)),
            Step::nothing()
        );
        assert!(f.is_visible());
        // Esc closes it.
        assert!(hides(f.dismiss()));
        assert!(!f.is_visible());
        assert_eq!(f.dismiss(), Step::nothing(), "already hidden");

        // Click-opened: the same, and a click outside (the foreground lost) closes it at once.
        assert!(shows(f.tray_click(), true));
        assert!(hides(f.focus_lost(false)));
        assert!(!f.is_visible());
    }

    #[test]
    fn a_focus_loss_nobody_announced_is_seen_by_the_poll() {
        let mut f = Flyout::default();
        let t0 = Instant::now();
        // Opened on purpose and observed in the foreground, then the user
        // Alt-Tabs or clicks another window and no Focused(false) arrives
        // (WebView2 child owned Win32 focus): the poll hides it at once —
        // even when the cursor stayed over the panel.
        f.open();
        assert_eq!(poll_focused(&mut f, ON_PANEL, t0), Step::nothing());
        assert!(f.has_seen_foreground());
        assert!(hides(poll(&mut f, ON_PANEL, t0 + POLL)));
        assert!(!f.is_visible());

        // Same after a hover-open that the user clicked inside.
        hover_open(&mut f);
        assert_eq!(f.focus_gained(), Step::nothing());
        assert!(hides(poll(&mut f, ELSEWHERE, t0 + Duration::from_secs(1))));
        assert!(!f.is_visible());

        // Focus lost while the cursor is on the tray icon waits for the click
        // toggle instead of hiding underneath it.
        f.open();
        assert_eq!(poll_focused(&mut f, ON_PANEL, t0), Step::nothing());
        assert_eq!(poll(&mut f, ON_ICON, t0 + POLL), Step::nothing());
        assert!(f.is_visible());
        assert!(hides(f.tray_click()));

        // An open that Windows never gave the foreground to (e.g. first-run
        // while the user is in another app) does not flash-close if the cursor
        // is on it, and closes after LEAVE_CLOSE when the cursor is elsewhere.
        f.open();
        assert_eq!(poll(&mut f, ON_PANEL, t0), Step::nothing());
        assert!(f.is_visible());
        assert_eq!(poll(&mut f, ELSEWHERE, t0 + POLL), Step::nothing());
        assert!(hides(poll(&mut f, ELSEWHERE, t0 + POLL + LEAVE_CLOSE)));
        assert!(!f.is_visible());
    }

    #[test]
    fn a_field_being_edited_keeps_an_unfocused_flyout_up() {
        let mut f = Flyout::default();
        hover_open(&mut f);
        assert_eq!(f.editing(true), Step::nothing());
        let t0 = Instant::now();
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0),
            Step::nothing(),
            "editing: no clock"
        );
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0 + Duration::from_secs(10)),
            Step::nothing()
        );
        assert!(f.is_visible());
        // Focus leaves the field while the pointer is still out: the clock starts.
        assert_eq!(f.editing(false), Step::nothing());
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0 + Duration::from_secs(11)),
            Step::nothing()
        );
        assert!(hides(poll(
            &mut f,
            ELSEWHERE,
            t0 + Duration::from_secs(11) + LEAVE_CLOSE
        )));
    }

    #[test]
    fn a_click_toggles_however_it_was_opened() {
        let mut f = Flyout::default();
        // Hidden → shown with the foreground; the hover timer a click pre-empts is off.
        let ticket = armed(f.tray_enter());
        assert!(shows(f.tray_click(), true));
        assert_eq!(f.fired(ticket, true), Step::nothing());
        assert!(hides(f.tray_click()), "shown → hidden");
        assert!(shows(f.tray_click(), true), "and back");
        // Hover-opened → a click hides it too.
        f.hidden();
        hover_open(&mut f);
        assert!(hides(f.tray_click()));
        assert!(!f.is_visible());
    }

    #[test]
    fn focus_lost_to_the_icon_itself_waits_for_the_click() {
        let mut f = Flyout::default();
        f.open();
        // Clicking the icon may take the foreground away first; that must not
        // hide the flyout, the click that follows toggles it.
        assert_eq!(f.focus_lost(true), Step::nothing());
        assert!(f.is_visible());
        assert!(hides(f.tray_click()), "the toggle sees it shown");
        // Anywhere else, losing the foreground hides it.
        f.open();
        assert!(hides(f.focus_lost(false)));
        assert_eq!(f.focus_lost(false), Step::nothing(), "already hidden");
    }

    #[test]
    fn an_open_on_purpose_has_the_foreground_and_drops_pending_timers() {
        let mut f = Flyout::default();
        let ticket = armed(f.tray_enter());
        assert!(shows(f.open(), true));
        assert_eq!(f.fired(ticket, true), Step::nothing());
        assert_eq!(f.tray_leave(), Step::nothing());
        let t0 = Instant::now();
        assert_eq!(
            poll_focused(&mut f, ELSEWHERE, t0),
            Step::nothing(),
            "the foreground keeps it up"
        );
        assert_eq!(
            poll_focused(&mut f, ELSEWHERE, t0 + Duration::from_secs(10)),
            Step::nothing()
        );
        assert!(f.is_visible());
    }

    #[test]
    fn stale_tickets_are_ignored() {
        let mut f = Flyout::default();
        let first = armed(f.tray_enter());
        f.tray_leave();
        let second = armed(f.tray_enter());
        assert_ne!(first, second);
        assert_eq!(f.fired(first, true), Step::nothing(), "the old ticket");
        assert!(shows(f.fired(second, true), false));
        // Re-entering the icon of a shown flyout arms nothing.
        assert_eq!(f.tray_enter(), Step::nothing());
    }

    #[test]
    fn a_leave_the_tray_never_sent_does_not_keep_the_flyout_up() {
        // Shown by hover, then the pointer leaves the icon without a
        // `tray_leave` (the tray only sends one after a second move): the
        // poll sees the cursor elsewhere and the clock starts.
        let mut f = Flyout::default();
        hover_open(&mut f);
        let t0 = Instant::now();
        assert_eq!(poll(&mut f, ELSEWHERE, t0), Step::nothing());
        assert!(!f.on_icon, "the poll corrected the flag");
        // The pointer back on the icon (no `tray_enter` either) holds it
        // and forgets the clock…
        assert_eq!(
            poll(&mut f, ON_ICON, t0 + Duration::from_millis(150)),
            Step::nothing()
        );
        assert!(f.is_visible());
        // …which starts afresh when the cursor is gone again.
        let gone = t0 + Duration::from_millis(300);
        assert_eq!(poll(&mut f, ELSEWHERE, gone), Step::nothing());
        assert!(hides(poll(&mut f, ELSEWHERE, gone + LEAVE_CLOSE)));
    }

    #[test]
    fn without_an_icon_rect_only_the_panel_counts() {
        let mut f = Flyout::default();
        f.open();
        f.focus_lost(false);
        hover_open(&mut f);
        let t0 = Instant::now();
        // Hidden in the overflow area: the cursor on the (unknown) icon is
        // "elsewhere" too.
        assert_eq!(f.poll(ON_ICON, PANEL, None, false, t0), Step::nothing());
        assert!(hides(f.poll(ON_ICON, PANEL, None, false, t0 + LEAVE_CLOSE)));
    }

    #[test]
    fn hiding_resets_what_was_reported() {
        let mut f = Flyout::default();
        f.open();
        f.editing(true);
        assert!(hides(f.dismiss()));
        // A stale "editing" from before the hide must not keep a later
        // hover-open flyout up for good.
        hover_open(&mut f);
        let t0 = Instant::now();
        assert_eq!(
            poll(&mut f, ELSEWHERE, t0),
            Step::nothing(),
            "no field: the clock starts"
        );
        assert!(hides(poll(&mut f, ELSEWHERE, t0 + LEAVE_CLOSE)));
    }

    #[test]
    fn the_gate_parks_until_shown_and_wakes_on_show() {
        let gate = Arc::new(Gate::new());
        let (tx, rx) = mpsc::channel();
        let poller = {
            let gate = Arc::clone(&gate);
            std::thread::spawn(move || {
                gate.wait_shown();
                tx.send(()).unwrap();
            })
        };
        // Hidden: the poller stays parked (it would report within a frame).
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "parked while hidden"
        );
        gate.set(true);
        rx.recv_timeout(Duration::from_secs(10))
            .expect("woken by the show");
        poller.join().unwrap();
        // Shown: no waiting.
        gate.wait_shown();
        // Hidden and shown again: the next poller parks, then wakes.
        gate.set(false);
        let (tx, rx) = mpsc::channel();
        let poller = {
            let gate = Arc::clone(&gate);
            std::thread::spawn(move || {
                gate.wait_shown();
                tx.send(()).unwrap();
            })
        };
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
        gate.set(true);
        rx.recv_timeout(Duration::from_secs(10)).unwrap();
        poller.join().unwrap();
    }

    fn work_area() -> Rect {
        Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        }
    }

    fn client() -> (i32, i32) {
        (340, 400)
    }

    #[test]
    fn the_panel_hangs_over_the_icon_above_a_bottom_taskbar() {
        // Icon 24×24 above a bottom taskbar; centred on it, bottom 4 px above it.
        let icon = Rect {
            x: 1700,
            y: 1056,
            w: 24,
            h: 24,
        };
        assert_eq!(
            place(Some(icon), work_area(), client(), Frame::default(), 4),
            (1542, 640)
        );
        // (the work area's bottom, 1040, is above the panel's preferred bottom)
        // The hidden frame is compensated: the client area, not the outer rect, lands there.
        let frame = Frame { left: 8, top: 1 };
        assert_eq!(
            place(Some(icon), work_area(), client(), frame, 4),
            (1534, 639)
        );
    }

    #[test]
    fn the_panel_is_clamped_into_the_work_area() {
        // Icon at the far left edge: centring would run off the screen.
        let icon = Rect {
            x: 0,
            y: 1056,
            w: 24,
            h: 24,
        };
        assert_eq!(
            place(Some(icon), work_area(), client(), Frame::default(), 4).0,
            0
        );
        // …and at the far right edge.
        let icon = Rect {
            x: 1896,
            y: 1056,
            w: 24,
            h: 24,
        };
        assert_eq!(
            place(Some(icon), work_area(), client(), Frame::default(), 4).0,
            1580
        );
        // A panel taller than the work area starts at its top.
        assert_eq!(
            place(Some(icon), work_area(), (340, 2000), Frame::default(), 4).1,
            0
        );
    }

    #[test]
    fn a_side_or_top_taskbar_puts_the_panel_against_the_work_area_edge() {
        // Taskbar on the right (48 px wide): the work area stops at 1872.
        let work = Rect {
            x: 0,
            y: 0,
            w: 1872,
            h: 1080,
        };
        let icon = Rect {
            x: 1888,
            y: 1000,
            w: 24,
            h: 24,
        };
        assert_eq!(
            place(Some(icon), work, client(), Frame::default(), 4),
            (1532, 596)
        );
        // Taskbar on top: the work area starts at 48; the panel goes under it.
        let work = Rect {
            x: 0,
            y: 48,
            w: 1920,
            h: 1032,
        };
        let icon = Rect {
            x: 900,
            y: 12,
            w: 24,
            h: 24,
        };
        assert_eq!(
            place(Some(icon), work, client(), Frame::default(), 4),
            (742, 48)
        );
        // A second monitor left of the primary: negative coordinates work the same.
        let work = Rect {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1040,
        };
        let icon = Rect {
            x: -400,
            y: 1056,
            w: 24,
            h: 24,
        };
        assert_eq!(
            place(Some(icon), work, client(), Frame::default(), 4),
            (-558, 640)
        );
    }

    #[test]
    fn without_an_icon_the_panel_goes_to_the_work_area_corner() {
        assert_eq!(
            place(None, work_area(), client(), Frame::default(), 4),
            (1572, 636)
        );
        let frame = Frame { left: 8, top: 1 };
        assert_eq!(place(None, work_area(), client(), frame, 4), (1564, 635));
    }

    #[test]
    fn the_height_fits_the_page_within_the_work_area() {
        // 1080p at 100 %: the page's height, within [96, 1064].
        assert_eq!(fit_height(312.0, 1040, 1.0), 312.0);
        assert_eq!(fit_height(40.0, 1040, 1.0), 96.0);
        assert_eq!(fit_height(5000.0, 1040, 1.0), 1024.0);
        // 150 %: a 1200 px work area is 800 logical px.
        assert_eq!(fit_height(5000.0, 1200, 1.5), 784.0);
        assert_eq!(fit_height(300.0, 1200, 1.5), 300.0);
        // A tiny work area never goes below the minimum.
        assert_eq!(fit_height(5000.0, 100, 1.0), 96.0);
    }

    #[test]
    fn a_css_size_rounds_up_to_physical_pixels() {
        // 100 %: as is.
        assert_eq!(physical((340.0, 313.0), 1.0), (340, 313));
        // 150 %: 469.5 px is 470 — never 469, which would show a scrollbar
        // for a third of a pixel.
        assert_eq!(physical((340.0, 313.0), 1.5), (510, 470));
        // 125 %: 391.25 → 392.
        assert_eq!(physical((340.0, 313.0), 1.25), (425, 392));
        // 200 %: exact.
        assert_eq!(physical((340.0, 313.0), 2.0), (680, 626));
    }

    #[test]
    fn rect_helpers() {
        let r = Rect {
            x: 10,
            y: 20,
            w: 30,
            h: 40,
        };
        assert_eq!(
            (r.right(), r.bottom(), r.center_x(), r.center_y()),
            (40, 60, 25, 40)
        );
        assert!(r.contains(10.0, 20.0) && r.contains(39.9, 59.9));
        assert!(!r.contains(40.0, 30.0) && !r.contains(25.0, 19.0));
    }
}
