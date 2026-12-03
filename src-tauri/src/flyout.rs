//! The tray flyout's behaviour, with no Tauri type in sight so it is
//! unit-tested on every host that can build the crate.
//!
//! Two pure halves:
//!
//! * [`Flyout`] — the state machine behind hover-open, leave-close, the
//!   click toggle, Esc and focus loss. Every input returns a [`Step`]: the
//!   [`Action`] to perform now and the timer to arm, if any. `app.rs` only
//!   performs the actions and times the timers.
//! * [`place`] — where the window goes for the tray icon's rect, the work
//!   area of the monitor holding it, the panel's size and the hidden frame
//!   Windows keeps around an undecorated window with a shadow.
//!
//! The rules (AGENTS.md "Window rules"): hovering the icon opens the flyout
//! after [`HOVER_OPEN`] *without taking focus*; a flyout nobody clicked
//! closes once the pointer has left both the icon and the panel for
//! [`LEAVE_CLOSE`], unless a text field has focus; a click on the icon
//! toggles, and the click-opened flyout takes focus and keeps it until Esc,
//! a click outside (focus lost) or the icon is clicked again.

use std::time::Duration;

/// Hovering the tray icon this long opens the flyout (no focus).
pub const HOVER_OPEN: Duration = Duration::from_millis(250);
/// The pointer left both the icon and the panel: close after this grace
/// (long enough to cross from the icon to the panel).
pub const LEAVE_CLOSE: Duration = Duration::from_millis(400);
/// Panel width, logical (CSS) px — the page lays out for exactly this.
pub const WIDTH: f64 = 340.0;
/// Height bounds, logical px: never less than a header and one line, never
/// more than the work area less [`MARGIN`] top and bottom.
pub const MIN_HEIGHT: f64 = 96.0;
/// Space kept between the panel and the edge of the work area, logical px.
pub const MARGIN: i32 = 8;
/// Space between the panel's bottom edge and the taskbar icon, logical px.
pub const GAP: i32 = 4;

/// A screen rectangle in physical pixels — what `TrayIcon::rect()` and
/// `Monitor::work_area()` give.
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

/// Which timer is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// The pointer rests on the icon: open when it fires.
    Hover,
    /// The pointer left both icon and panel: close when it fires.
    Grace,
}

/// A timer the caller must fire through [`Flyout::fired`] after `after`,
/// with `ticket` — a timer fired for an older ticket is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Armed {
    pub timer: Timer,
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

/// The flyout's state: whether it is up, whether the user clicked it into
/// focus (then only Esc, a click outside or the icon closes it), where the
/// pointer is, whether a text field has focus, and the timer in flight.
#[derive(Debug, Default)]
pub struct Flyout {
    visible: bool,
    focused: bool,
    on_icon: bool,
    on_panel: bool,
    editing: bool,
    timer: Option<(Timer, u64)>,
    tickets: u64,
}

impl Flyout {
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Pointer entered the tray icon: arm the hover-open timer unless the
    /// flyout is already up.
    pub fn tray_enter(&mut self) -> Step {
        self.on_icon = true;
        if self.visible {
            return Step::nothing();
        }
        Step::nothing().with(self.arm(Timer::Hover, HOVER_OPEN))
    }

    /// Pointer left the tray icon: an armed hover-open is off; an
    /// unclicked flyout starts its leave-close grace.
    pub fn tray_leave(&mut self) -> Step {
        self.on_icon = false;
        self.cancel(Timer::Hover);
        self.leave_check(Step::nothing())
    }

    /// Left-click on the icon: toggles. Shown, it hides — however it was
    /// opened; hidden, it opens with focus.
    pub fn tray_click(&mut self) -> Step {
        self.cancel_all();
        if self.visible {
            self.hidden();
            Step::hide()
        } else {
            self.visible = true;
            Step::show(true)
        }
    }

    /// The page reports where the pointer is and whether a text field has
    /// focus (`editing`); `on_icon` is where the shell sees the cursor right
    /// now (a `tray_leave` the tray never sent — it only notices a leave
    /// after a second move on the icon — must not keep the flyout up for
    /// good). The pointer on the panel, or a field being edited, keeps an
    /// unclicked flyout up; all gone, it starts its grace.
    pub fn panel_hover(&mut self, inside: bool, editing: bool, on_icon: bool) -> Step {
        self.on_panel = inside;
        self.editing = editing;
        self.on_icon = on_icon;
        self.leave_check(Step::nothing())
    }

    /// The window gained focus (the user clicked inside it): from now on it
    /// stays until dismissed.
    pub fn focus_gained(&mut self) -> Step {
        self.focused = true;
        self.cancel(Timer::Grace);
        Step::nothing()
    }

    /// The window lost focus — a click outside, Alt-Tab. `over_icon`: the
    /// cursor is on the tray icon at that moment, i.e. the click that took
    /// the focus is the icon's own and its toggle follows; let that decide.
    pub fn focus_lost(&mut self, over_icon: bool) -> Step {
        self.focused = false;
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
    /// shown and focused.
    pub fn open(&mut self) -> Step {
        self.cancel_all();
        self.visible = true;
        self.focused = true;
        Step::show(true)
    }

    /// A timer fired. Acts only if it is the one armed, with its ticket;
    /// `on_icon` is where the shell sees the cursor now — the hover-open is
    /// off if the pointer is gone, the grace is cancelled if it came back.
    pub fn fired(&mut self, timer: Timer, ticket: u64, on_icon: bool) -> Step {
        if self.timer != Some((timer, ticket)) {
            return Step::nothing();
        }
        self.timer = None;
        self.on_icon = on_icon;
        match timer {
            Timer::Hover if !self.visible && on_icon => {
                self.visible = true;
                Step::show(false)
            }
            Timer::Grace if self.visible && !self.kept_up() => {
                self.hidden();
                Step::hide()
            }
            _ => Step::nothing(),
        }
    }

    /// The window was hidden behind our back (nothing does that today, but
    /// the state must not drift).
    pub fn hidden(&mut self) {
        self.cancel_all();
        self.visible = false;
        self.focused = false;
        self.on_panel = false;
        self.editing = false;
    }

    fn kept_up(&self) -> bool {
        self.focused || self.on_icon || self.on_panel || self.editing
    }

    /// An unclicked flyout the pointer has left entirely gets its grace
    /// timer; one that is held up (or not shown) does not.
    fn leave_check(&mut self, step: Step) -> Step {
        if !self.visible || self.kept_up() {
            self.cancel(Timer::Grace);
            return step;
        }
        step.with(self.arm(Timer::Grace, LEAVE_CLOSE))
    }

    fn arm(&mut self, timer: Timer, after: Duration) -> Armed {
        self.tickets += 1;
        let ticket = self.tickets;
        self.timer = Some((timer, ticket));
        Armed {
            timer,
            after,
            ticket,
        }
    }

    fn cancel(&mut self, timer: Timer) {
        if self.timer.is_some_and(|(t, _)| t == timer) {
            self.timer = None;
        }
    }

    fn cancel_all(&mut self) {
        self.timer = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOVER: Timer = Timer::Hover;
    const GRACE: Timer = Timer::Grace;

    /// The ticket of the timer a step armed, with its kind.
    fn armed(step: Step) -> (Timer, u64) {
        let t = step.timer.expect("a timer was armed");
        (t.timer, t.ticket)
    }

    fn shows(step: Step, focus: bool) -> bool {
        step.action == Action::Show { focus }
    }

    fn hides(step: Step) -> bool {
        step.action == Action::Hide
    }

    #[test]
    fn hover_opens_after_a_pause_without_focus() {
        let mut f = Flyout::default();
        let (timer, ticket) = armed(f.tray_enter());
        assert_eq!(timer, HOVER);
        assert!(
            shows(f.fired(HOVER, ticket, true), false),
            "no focus on hover"
        );
        assert!(f.is_visible());
        assert_eq!(f.fired(HOVER, ticket, true), Step::nothing(), "once");
    }

    #[test]
    fn leaving_the_icon_before_the_pause_cancels_the_open() {
        let mut f = Flyout::default();
        let (_, ticket) = armed(f.tray_enter());
        assert_eq!(f.tray_leave(), Step::nothing(), "hidden: nothing to close");
        assert_eq!(
            f.fired(HOVER, ticket, true),
            Step::nothing(),
            "the ticket is gone"
        );
        assert!(!f.is_visible());
    }

    #[test]
    fn a_hover_opened_flyout_closes_after_the_grace_once_the_pointer_left_both() {
        let mut f = Flyout::default();
        let (_, ticket) = armed(f.tray_enter());
        f.fired(HOVER, ticket, true);
        // Pointer on its way from the icon to the panel: the grace starts…
        let (timer, grace) = armed(f.tray_leave());
        assert_eq!(timer, GRACE);
        // …and is cancelled when it reaches the panel.
        assert_eq!(f.panel_hover(true, false, false), Step::nothing());
        assert_eq!(f.fired(GRACE, grace, false), Step::nothing(), "cancelled");
        assert!(f.is_visible());
        // Leaving the panel: grace again, then it closes.
        let (timer, grace) = armed(f.panel_hover(false, false, false));
        assert_eq!(timer, GRACE);
        assert!(hides(f.fired(GRACE, grace, false)));
        assert!(!f.is_visible());
    }

    #[test]
    fn a_field_being_edited_keeps_an_unclicked_flyout_up() {
        let mut f = Flyout::default();
        let (_, ticket) = armed(f.tray_enter());
        f.fired(HOVER, ticket, true);
        f.tray_leave();
        assert_eq!(
            f.panel_hover(false, true, false),
            Step::nothing(),
            "editing: no timer"
        );
        assert!(f.is_visible());
        // Focus leaves the field while the pointer is still out: grace.
        let (timer, _) = armed(f.panel_hover(false, false, false));
        assert_eq!(timer, GRACE);
    }

    #[test]
    fn a_clicked_flyout_stays_until_esc_focus_loss_or_the_icon() {
        let mut f = Flyout::default();
        // Hover-opened, then the user clicks inside: it gains focus.
        let (_, ticket) = armed(f.tray_enter());
        f.fired(HOVER, ticket, true);
        assert_eq!(f.focus_gained(), Step::nothing());
        // The pointer leaving both no longer closes it.
        assert_eq!(f.tray_leave(), Step::nothing(), "no grace timer");
        assert_eq!(
            f.panel_hover(false, false, false),
            Step::nothing(),
            "none either"
        );
        assert!(f.is_visible());
        // Esc closes it.
        assert!(hides(f.dismiss()));
        assert!(!f.is_visible());
        assert_eq!(f.dismiss(), Step::nothing(), "already hidden");

        // Click-opened: the same, and a click outside (focus lost) closes it.
        assert!(shows(f.tray_click(), true));
        assert!(hides(f.focus_lost(false)));
        assert!(!f.is_visible());
    }

    #[test]
    fn a_click_toggles_however_it_was_opened() {
        let mut f = Flyout::default();
        // Hidden → shown with focus; the hover timer a click pre-empts is off.
        let (_, ticket) = armed(f.tray_enter());
        assert!(shows(f.tray_click(), true));
        assert_eq!(f.fired(HOVER, ticket, true), Step::nothing());
        assert!(hides(f.tray_click()), "shown → hidden");
        assert!(shows(f.tray_click(), true), "and back");
        // Hover-opened → a click hides it too.
        f.hidden();
        let (_, ticket) = armed(f.tray_enter());
        f.fired(HOVER, ticket, true);
        assert!(hides(f.tray_click()));
    }

    #[test]
    fn focus_lost_to_the_icon_itself_waits_for_the_click() {
        let mut f = Flyout::default();
        f.open();
        // Clicking the icon may deactivate the window first; that must not
        // hide the flyout, the click that follows toggles it.
        assert_eq!(f.focus_lost(true), Step::nothing());
        assert!(f.is_visible());
        assert!(hides(f.tray_click()), "the toggle sees it shown");
        // Anywhere else, losing focus hides it.
        f.open();
        assert!(hides(f.focus_lost(false)));
        assert_eq!(f.focus_lost(false), Step::nothing(), "already hidden");
    }

    #[test]
    fn an_open_on_purpose_is_focused_and_drops_pending_timers() {
        let mut f = Flyout::default();
        let (_, ticket) = armed(f.tray_enter());
        assert!(shows(f.open(), true));
        assert_eq!(f.fired(HOVER, ticket, true), Step::nothing());
        assert_eq!(f.tray_leave(), Step::nothing(), "focused: stays");
    }

    #[test]
    fn stale_tickets_and_the_wrong_timer_are_ignored() {
        let mut f = Flyout::default();
        let (_, first) = armed(f.tray_enter());
        f.tray_leave();
        let (_, second) = armed(f.tray_enter());
        assert_ne!(first, second);
        assert_eq!(
            f.fired(HOVER, first, true),
            Step::nothing(),
            "the old ticket"
        );
        assert_eq!(
            f.fired(GRACE, second, true),
            Step::nothing(),
            "the wrong timer"
        );
        assert!(shows(f.fired(HOVER, second, true), false));
        // Re-entering the icon of a shown flyout arms nothing.
        assert_eq!(f.tray_enter(), Step::nothing());
    }

    #[test]
    fn a_leave_the_tray_never_sent_does_not_keep_the_flyout_up() {
        // The pointer lands on the icon with one message and is gone before
        // the pause: the shell sees the cursor elsewhere when the timer
        // fires, and nothing opens.
        let mut f = Flyout::default();
        let (_, ticket) = armed(f.tray_enter());
        assert_eq!(f.fired(HOVER, ticket, false), Step::nothing());
        assert!(!f.is_visible());
        // Shown by hover, then the pointer leaves the icon without a
        // `tray_leave`: the page's next report carries the cursor's real
        // position, and the grace starts.
        let (_, ticket) = armed(f.tray_enter());
        f.fired(HOVER, ticket, true);
        let (timer, _) = armed(f.panel_hover(false, false, false));
        assert_eq!(timer, GRACE);
        // The pointer back on the icon (no `tray_enter` either) cancels it.
        assert_eq!(f.panel_hover(false, false, true), Step::nothing());
        assert!(f.is_visible());
        // Gone again when the grace fires: closes.
        let (_, ticket) = armed(f.panel_hover(false, false, false));
        assert!(hides(f.fired(GRACE, ticket, false)));
    }

    #[test]
    fn hiding_resets_what_the_page_reported() {
        let mut f = Flyout::default();
        f.open();
        f.panel_hover(true, true, false);
        assert!(hides(f.dismiss()));
        // A stale "editing" from before the hide must not keep a later
        // hover-open flyout up for good.
        let (_, ticket) = armed(f.tray_enter());
        f.fired(HOVER, ticket, true);
        let (timer, _) = armed(f.tray_leave());
        assert_eq!(timer, GRACE);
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
