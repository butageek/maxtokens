//! The flyout's single clock.
//!
//! A 150 ms cursor poll against the panel's outer rect, the tray icon's rect
//! and `GetForegroundWindow` feeds `maxtokens_logic::flyout::Flyout`. The
//! window's own signals have gaps a no-activate flyout exposes (no blur when
//! the user clicks elsewhere; tray enter/leave arrives only after a second
//! move), so this thread is the authority, while tray events and GPUI's Esc /
//! inner-click wake it immediately.
//!
//! It owns the [`Flyout`] state machine and performs its [`Action`]s through
//! [`FlyoutWindow`] — the UI thread only renders.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use maxtokens_logic::flyout::{Action, Flyout, Rect, Step, LEAVE_CLOSE, POLL};

use crate::app::AppEvent;
use crate::shell::flyout::FlyoutWindow;
use crate::shell::tray::{self, TrayHandle};
use crate::shell::{cursor_pos, foreground_is};

/// Wake-ups from the tray window and the GPUI view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogEvent {
    TrayEnter,
    TrayClick,
    /// Right-click tray, Esc, or another explicit dismissal.
    Dismiss,
    /// The tray menu's "Open" / a second launch.
    Open,
    /// The user clicked inside: keep it up until dismissed.
    Pin,
}

/// Spawns the watchdog. The thread lives until the app exits.
pub fn start(
    window: Arc<FlyoutWindow>,
    tray: TrayHandle,
    app_tx: Sender<AppEvent>,
    rx: Receiver<WatchdogEvent>,
) {
    let spawned = std::thread::Builder::new()
        .name("maxtokens-flyout-watchdog".into())
        .spawn(move || run(window, tray, app_tx, rx));
    if let Err(e) = spawned {
        eprintln!("maxtokens: cannot start the flyout watchdog: {e}");
    }
}

fn run(
    window: Arc<FlyoutWindow>,
    tray: TrayHandle,
    app_tx: Sender<AppEvent>,
    rx: Receiver<WatchdogEvent>,
) {
    let mut flyout = Flyout::default();
    let mut hover_ticket: Option<u64> = None;
    let mut hover_deadline: Option<Instant> = None;
    let mut focus_grace_until: Option<Instant> = None;

    loop {
        let now = Instant::now();
        let timeout = if flyout.is_visible() {
            POLL
        } else if let Some(deadline) = hover_deadline {
            deadline.saturating_duration_since(now)
        } else {
            Duration::from_secs(3600)
        };

        match rx.recv_timeout(timeout) {
            Ok(event) => match event {
                WatchdogEvent::TrayEnter => {
                    // Explorer emits WM_MOUSEMOVE for every pixel crossed on
                    // the icon; avoid resetting an already-armed hover timer.
                    if !flyout.is_visible() && hover_deadline.is_none() {
                        let step = flyout.tray_enter();
                        if let Some(timer) = step.timer {
                            hover_ticket = Some(timer.ticket);
                            hover_deadline = Some(Instant::now() + timer.after);
                        }
                    }
                }
                WatchdogEvent::TrayClick => {
                    hover_ticket = None;
                    hover_deadline = None;
                    let step = flyout.tray_click();
                    if flyout.is_visible() {
                        focus_grace_until = Some(Instant::now() + Duration::from_millis(400));
                    }
                    perform(step, &window, &app_tx);
                }
                WatchdogEvent::Dismiss => {
                    hover_ticket = None;
                    hover_deadline = None;
                    let step = flyout.dismiss();
                    perform(step, &window, &app_tx);
                }
                WatchdogEvent::Open => {
                    hover_ticket = None;
                    hover_deadline = None;
                    let step = flyout.open();
                    focus_grace_until = Some(Instant::now() + Duration::from_millis(400));
                    window.set_passive(false);
                    perform(step, &window, &app_tx);
                }
                WatchdogEvent::Pin => {
                    window.pin();
                    flyout.focus_gained();
                    focus_grace_until = Some(Instant::now() + Duration::from_millis(400));
                }
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        let now = Instant::now();
        if !flyout.is_visible() {
            if let (Some(ticket), Some(deadline)) = (hover_ticket, hover_deadline) {
                if now >= deadline {
                    hover_deadline = None;
                    hover_ticket = None;
                    let (icon, work) = geometry(&tray, &window);
                    let _ = work;
                    let on_icon = icon.is_some_and(|rect| {
                        let cursor = cursor_pos();
                        rect.contains(cursor.0, cursor.1)
                    });
                    let step = flyout.fired(ticket, on_icon);
                    perform(step, &window, &app_tx);
                    if flyout.is_visible() {
                        window.set_passive(true);
                    }
                }
            }
            continue;
        }

        let cursor = cursor_pos();
        let panel = window.outer_rect().unwrap_or_default();
        let icon = tray::icon_rect(tray.tray_hwnd());
        let focused = foreground_is(window.hwnd());
        if let Some(grace) = focus_grace_until {
            if focused || now >= grace {
                focus_grace_until = None;
            } else {
                // Wait for Windows/GPUI activation to land instead of faking
                // `focused = true` (which would falsely set `seen_foreground`
                // and hide the flyout the instant the grace ends).
                continue;
            }
        }
        let step = flyout.poll(cursor, panel, icon, focused, now);
        perform(step, &window, &app_tx);
    }
}

/// Screen geometry used by the hover-open test (and kept in one place with
/// the placement contract).
fn geometry(tray: &TrayHandle, window: &FlyoutWindow) -> (Option<Rect>, Option<Rect>) {
    let icon = tray::icon_rect(tray.tray_hwnd());
    let work = icon
        .map(|rect| crate::shell::work_area_at(rect.center_x(), rect.center_y()))
        .unwrap_or_else(|| crate::shell::work_area_at(0, 0));
    let _ = window;
    (icon, work)
}

fn perform(step: Step, window: &FlyoutWindow, app_tx: &Sender<AppEvent>) {
    match step.action {
        Action::Show { focus } => {
            if focus {
                window.set_passive(false);
            }
            window.show(focus);
            let _ = app_tx.send(AppEvent::FlyoutShown);
        }
        Action::Hide => {
            window.hide();
            let _ = app_tx.send(AppEvent::FlyoutHidden);
        }
        Action::Nothing => {}
    }
}

/// `LEAVE_CLOSE` is part of this module's contract (the state machine owns the
/// actual grace); referenced here so the value stays visible next to `POLL`.
#[allow(dead_code)]
const WATCHDOG_GRACE: Duration = LEAVE_CLOSE;
