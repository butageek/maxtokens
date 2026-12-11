//! The docked update footer: an available release, an install in progress, or
//! the failure banner that points at `update.log`.

use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::update::{self, State};

use crate::app::AppState;
use crate::theme::Palette;
use crate::views::{message_bar, pill_button, BarTone};

use super::flyout_window::FlyoutView;

pub fn render(
    state: &std::sync::Arc<AppState>,
    p: &Palette,
    this: WeakEntity<FlyoutView>,
) -> Option<AnyElement> {
    let updater_state = state.updates.state();
    let view = update::view(&updater_state);
    let (tone, title) = match &updater_state {
        State::Available(version) => (BarTone::Info, format!("Update v{version} is available")),
        State::Installing(version) => (
            BarTone::Caution,
            format!("Installing v{version} — MaxTokens restarts when it is done"),
        ),
        State::InstallFailed(version) => (
            BarTone::Danger,
            format!("Update to v{version} did not complete"),
        ),
        State::Failed(_) => (BarTone::Caution, "Update check failed".to_string()),
        _ => return None,
    };

    let action = match &updater_state {
        State::Available(version) | State::InstallFailed(version) => {
            let install_state = std::sync::Arc::clone(state);
            let label = if matches!(&updater_state, State::InstallFailed(_)) {
                "Retry".to_string()
            } else {
                format!("Install v{version}")
            };
            let button =
                pill_button(p, "update-install", label, true).on_click(move |_, _window, _cx| {
                    if let Err(e) = update::install_in_background(&install_state.updates) {
                        eprintln!("maxtokens: cannot install the update: {e}");
                    }
                });
            Some(button.into_any_element())
        }
        State::Failed(_) => {
            let retry_state = std::sync::Arc::clone(state);
            let button = pill_button(p, "update-recheck", "Check again", false).on_click(
                move |_, _window, _cx| {
                    update::check_in_background(&retry_state.updates);
                },
            );
            Some(button.into_any_element())
        }
        _ => None,
    };

    let _ = this;
    Some(
        div()
            .w_full()
            .pt(px(2.0))
            .child(message_bar(
                p,
                tone,
                title,
                view.status.map(|s| s.into()),
                action,
            ))
            .into_any_element(),
    )
}
