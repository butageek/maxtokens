//! First-run empty state and the short "waiting for the first reading" state.

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::AppState;
use crate::theme::Palette;
use crate::views::{pill_button, text};

use super::flyout_window::FlyoutView;

pub fn render(
    state: &std::sync::Arc<AppState>,
    p: &Palette,
    this: WeakEntity<FlyoutView>,
) -> AnyElement {
    let key_error = state.keys_error();
    let mut card = div()
        .w_full()
        .py(px(8.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .child(img("icon.png").size(px(38.0)).rounded(px(8.0)))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(p.text_primary))
                .child("See your limits before you hit them"),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(rgb(p.text_secondary))
                .text_center()
                .child(
                    "Add an API key for z.ai or OpenCode Go, or sign in with the Codex CLI, \
                     and their remaining quota appears here and in the tray tooltip.",
                ),
        );

    if let Some(error) = key_error {
        card = card.child(
            div()
                .w_full()
                .rounded(px(6.0))
                .border_1()
                .border_color(rgba(p.danger_border))
                .bg(rgba(p.danger_bg))
                .px(px(8.0))
                .py(px(6.0))
                .text_size(px(11.0))
                .text_color(rgb(p.danger_fg))
                .child(error),
        );
    }

    let add =
        pill_button(p, "empty-add-key", "Add API key", true).on_click(move |_, _window, cx| {
            let _ = this.update(cx, |this, cx| this.add_key(cx));
        });

    card.child(add)
        .child(
            text(
                "Environment variables ZAI_API_KEY / OPENCODE_GO_API_KEY work too, as does a Codex CLI login (`codex login`).",
                10.5,
                p.text_tertiary,
            )
            .text_center(),
        )
        .into_any_element()
}

/// Keys are saved but no provider has answered yet.
pub fn waiting(state: &AppState, p: &Palette) -> AnyElement {
    let detail = state
        .keys()
        .iter()
        .filter(|info| info.from_env || info.stored || info.local_ready)
        .map(|info| info.name)
        .collect::<Vec<_>>()
        .join(", ");
    div()
        .w_full()
        .py(px(14.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(p.text_primary))
                .child("Waiting for the first reading…"),
        )
        .child(
            text(
                if detail.is_empty() {
                    "The provider has not answered yet.".to_string()
                } else {
                    detail.to_string()
                },
                11.5,
                p.text_secondary,
            )
            .text_center(),
        )
        .into_any_element()
}
