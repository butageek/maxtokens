//! The flyout's single clock.
//!
//! A 150 ms cursor poll against the panel's outer rect, the tray icon's rect
//! and `GetForegroundWindow` feeds `maxtokens_logic::flyout::Flyout`.
//!
//! This thread ONLY performs read-only Win32 queries and owns the pure
//! [`Flyout`] state machine. Every mutating window action (`ShowFlyout`,
//! `HideFlyout`, `PinFlyout`) is sent over `app_tx` so GPUI's UI thread
//! performs `SetWindowPos`, fades, and activation without cross-thread
//! deadlocks.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use maxtokens_logic::flyout::{Action, Flyout, Step, LEAVE_CLOSE, POLL};

use crate::app::AppEvent;
use crate::shell::flyout::FlyoutWindow;
use crate::shell::tray::TrayHandle;
use crate::shell::{cursor_pos, diag, foreground_is};

/// Wake-ups from the tray callback and GPUI view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogEvent {
    TrayEnter,
    TrayLeave,
    TrayClick,
    /// Right-click tray, Esc, or another explicit dismissal.
    Dismiss,
    /// The tray menu's "Open", first run, `--open`, or a second launch.
    Open,
    /// The user clicked inside: keep it up until dismissed.
    Pin,
}

/// Spawns the watchdog thread. Lives until `rx` disconnects.
pub fn start(
    window: Arc<FlyoutWindow>,
    tray: TrayHandle,
    app_tx: async_channel::Sender<AppEvent>,
    rx: Receiver<WatchdogEvent>,
) {
    let spawned = std::thread::Builder::new()
        .name("maxtokens-flyout-watchdog".into())
        .spawn(move || run(window, tray, app_tx, rx));
    if let Err(e) = spawned {
        diag(&format!("cannot start the flyout watchdog: {e}"));
    }
}

fn run(
    window: Arc<FlyoutWindow>,
    tray: TrayHandle,
    app_tx: async_channel::Sender<AppEvent>,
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
                    if !flyout.is_visible() && hover_deadline.is_none() {
                        let step = flyout.tray_enter();
                        if let Some(timer) = step.timer {
                            hover_ticket = Some(timer.ticket);
                            hover_deadline = Some(Instant::now() + timer.after);
                        }
                    }
                }
                WatchdogEvent::TrayLeave => {
                    let step = flyout.tray_leave();
                    if !flyout.is_visible() {
                        hover_ticket = None;
                        hover_deadline = None;
                    }
                    perform(step, &app_tx);
                }
                WatchdogEvent::TrayClick => {
                    hover_ticket = None;
                    hover_deadline = None;
                    let step = flyout.tray_click();
                    if flyout.is_visible() {
                        focus_grace_until = Some(Instant::now() + Duration::from_millis(600));
                    }
                    perform(step, &app_tx);
                }
                WatchdogEvent::Dismiss => {
                    hover_ticket = None;
                    hover_deadline = None;
                    focus_grace_until = None;
                    let step = flyout.dismiss();
                    perform(step, &app_tx);
                }
                WatchdogEvent::Open => {
                    hover_ticket = None;
                    hover_deadline = None;
                    let step = flyout.open();
                    focus_grace_until = Some(Instant::now() + Duration::from_millis(600));
                    perform(step, &app_tx);
                }
                WatchdogEvent::Pin => {
                    flyout.focus_gained();
                    focus_grace_until = Some(Instant::now() + Duration::from_millis(400));
                    let _ = app_tx.try_send(AppEvent::PinFlyout);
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
                    let icon = tray.icon_rect();
                    let on_icon = icon.is_some_and(|rect| {
                        let cursor = cursor_pos();
                        rect.contains(cursor.0, cursor.1)
                    });
                    let step = flyout.fired(ticket, on_icon);
                    perform(step, &app_tx);
                }
            }
            continue;
        }

        let cursor = cursor_pos();
        let panel = window.outer_rect().unwrap_or_default();
        let icon = tray.icon_rect();
        let focused = foreground_is(window.hwnd());
        if let Some(grace) = focus_grace_until {
            if focused || now >= grace {
                focus_grace_until = None;
            } else {
                // Give GPUI's UI thread time to paint, fade and activate the
                // flyout before polling focus; never fake `focused = true`.
                continue;
            }
        }
        let step = flyout.poll(cursor, panel, icon, focused, now);
        perform(step, &app_tx);
    }
}

fn perform(step: Step, app_tx: &async_channel::Sender<AppEvent>) {
    match step.action {
        Action::Show { focus } => {
            diag(&format!("watchdog -> ShowFlyout(focus={focus})"));
            let _ = app_tx.try_send(AppEvent::ShowFlyout { focus });
        }
        Action::Hide => {
            diag("watchdog -> HideFlyout");
            let _ = app_tx.try_send(AppEvent::HideFlyout);
        }
        Action::Nothing => {}
    }
}

#[allow(dead_code)]
const WATCHDOG_GRACE: Duration = LEAVE_CLOSE;
