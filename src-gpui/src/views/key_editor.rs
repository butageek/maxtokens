//! One provider's credential editor inside Settings → Providers.
//!
//! Input, Test (one request off the UI thread, nothing saved), Save (Windows
//! Credential Manager + `Host::reconfigure`), Remove. An environment variable
//! wins over the store, so the field disappears and the badge says which
//! variable to clear instead.

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::format;
use usage_core::keystore::{self, KeyInfo};
use usage_core::model::Provider;

use crate::theme::Palette;
use crate::views::{message_bar, text, BarTone};

use super::settings_window::SettingsView;

pub struct KeyEditor {
    pub provider: Provider,
    pub input: Entity<InputState>,
    pub testing: bool,
    pub saving: bool,
    pub status: Option<Result<String, String>>,
    _input_sub: Subscription,
}

impl KeyEditor {
    pub fn new(
        provider: Provider,
        state: &crate::app::AppState,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Self {
        let stored = state
            .keys()
            .into_iter()
            .any(|info| info.provider == provider && info.stored);
        let placeholder = if stored {
            "Saved — paste a key to replace it".to_string()
        } else {
            "Paste your API key".to_string()
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .masked(true)
        });
        let input_sub = cx.observe(&input, |_view, _input, cx| cx.notify());
        Self {
            provider,
            input,
            testing: false,
            saving: false,
            status: None,
            _input_sub: input_sub,
        }
    }

    fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }
}

fn outline_button(
    p: &Palette,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    let ink = if enabled {
        p.text_primary
    } else {
        p.text_disabled
    };
    let hover = p.hover;
    let mut button = div()
        .id(id)
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(p.surface))
        .border_1()
        .border_color(rgba(if enabled {
            p.stroke_strong
        } else {
            p.stroke_faint
        }))
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(ink))
        .child(label.into());
    if enabled {
        button = button
            .cursor_pointer()
            .hover(move |this| this.bg(rgba(hover)));
    } else {
        button = button.opacity(0.6);
    }
    button
}

fn remove_button(p: &Palette, id: impl Into<ElementId>, enabled: bool) -> Stateful<Div> {
    let ink = if enabled {
        p.danger_fg
    } else {
        p.text_disabled
    };
    let hover_bg = p.danger_bg;
    let mut button = div()
        .id(id)
        .h(px(26.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .text_color(rgb(ink))
        .child("Remove");
    if enabled {
        button = button
            .cursor_pointer()
            .hover(move |this| this.bg(rgba(hover_bg)));
    } else {
        button = button.opacity(0.55);
    }
    button
}

pub fn render(
    editor: &KeyEditor,
    p: &Palette,
    info: Option<&KeyInfo>,
    this: WeakEntity<SettingsView>,
    view: &SettingsView,
    cx: &mut Context<SettingsView>,
) -> Div {
    let provider = editor.provider;
    let from_env = info.is_some_and(|info| info.from_env);
    let stored = info.is_some_and(|info| info.stored);
    let key_var = info
        .map(|info| info.key_var)
        .unwrap_or_else(|| usage_core::keys::key_var(provider));
    let hint = info
        .map(|info| info.hint)
        .unwrap_or_else(|| usage_core::keys::key_source(provider));

    let mut card = div()
        .w_full()
        .rounded(px(8.0))
        .border_1()
        .border_color(rgba(p.stroke))
        .bg(rgb(p.surface_card))
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(crate::views::provider_tile(p, provider, 26.0))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(p.text_primary))
                                .child(provider.display_name()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(p.text_secondary))
                                .child(format!("{key_var} · Windows Credential Manager")),
                        ),
                )
                .when(from_env, |this| {
                    this.child(
                        div()
                            .flex_none()
                            .h(px(18.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .bg(rgba(p.brand_tint))
                            .text_size(px(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.primary))
                            .child("environment"),
                    )
                })
                .when(stored && !from_env, |this| {
                    this.child(
                        div()
                            .flex_none()
                            .h(px(18.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .bg(rgba(p.success_bg))
                            .text_size(px(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.success_fg))
                            .child("saved"),
                    )
                })
                .when(!stored && !from_env, |this| {
                    this.child(
                        div()
                            .flex_none()
                            .h(px(18.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .bg(rgb(p.surface_muted))
                            .text_size(px(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.text_secondary))
                            .child("not set"),
                    )
                }),
        );

    if from_env {
        card = card.child(message_bar(
            p,
            BarTone::Info,
            format!("Set by {key_var}"),
            Some(
                "The environment variable wins. Clear it (then start MaxTokens again) to save a key here."
                    .into(),
            ),
            None,
        ));
    } else {
        let raw = editor.value(cx);
        let can_test = !(editor.testing || editor.saving) && (!raw.trim().is_empty() || stored);
        let can_save = !(editor.testing || editor.saving) && !raw.trim().is_empty();
        let input = Input::new(&editor.input).w_full().h(px(30.0)).mask_toggle();
        card = card.child(input);

        let test_this = this.clone();
        let test_state = std::sync::Arc::clone(&view.state);
        let test_raw = raw.clone();
        let test = outline_button(
            p,
            ("key-test", editor.input.entity_id()),
            if editor.testing { "Testing…" } else { "Test" },
            can_test,
        );
        let test = if can_test {
            test.on_click(move |_, window, cx| {
                let key = test_raw.clone();
                let state = std::sync::Arc::clone(&test_state);
                let weak = test_this.clone();
                let _ = weak.update(cx, |view, cx| {
                    if let Some(editor) = view.editor_mut(provider) {
                        editor.testing = true;
                        editor.status = None;
                    }
                    cx.notify();
                });
                let task = cx
                    .background_executor()
                    .spawn(async move { state.host.test_key(provider, &key) });
                window
                    .spawn(cx, async move |cx| {
                        let result = task.await;
                        let _ = cx.update(|window, cx| {
                            let _ = weak.update(cx, |view, cx| {
                                view.finish_test(provider, result, window, cx)
                            });
                        });
                    })
                    .detach();
            })
        } else {
            test
        };

        let save_this = this.clone();
        let save_state = std::sync::Arc::clone(&view.state);
        let save_raw = raw.clone();
        let save = crate::views::pill_button(
            p,
            ("key-save", editor.input.entity_id()),
            if editor.saving {
                "Saving…"
            } else if stored {
                "Replace key"
            } else {
                "Save"
            },
            true,
        );
        let save = if can_save {
            save.on_click(move |_, window, cx| {
                let key = save_raw.trim().to_string();
                let state = std::sync::Arc::clone(&save_state);
                let weak = save_this.clone();
                let validated = match keystore::validate(&key) {
                    Ok(key) => key,
                    Err(e) => {
                        let _ = weak.update(cx, |view, cx| {
                            if let Some(editor) = view.editor_mut(provider) {
                                editor.status = Some(Err(e.to_string()));
                            }
                            cx.notify();
                        });
                        return;
                    }
                };
                let _ = weak.update(cx, |view, cx| {
                    if let Some(editor) = view.editor_mut(provider) {
                        editor.saving = true;
                        editor.status = None;
                    }
                    cx.notify();
                });
                let task = cx.background_executor().spawn(async move {
                    state
                        .host
                        .keys()
                        .set(provider, &validated)
                        .map_err(|e| e.to_string())?;
                    state.host.reconfigure().map_err(|e| e.to_string())
                });
                window
                    .spawn(cx, async move |cx| {
                        let result = task.await;
                        let _ = cx.update(|window, cx| {
                            let _ = weak.update(cx, |view, cx| {
                                view.finish_save(provider, result, window, cx)
                            });
                        });
                    })
                    .detach();
            })
        } else {
            save.opacity(0.55)
        };

        let remove_this = this.clone();
        let remove_state = std::sync::Arc::clone(&view.state);
        let remove = remove_button(
            p,
            ("key-remove", editor.input.entity_id()),
            stored && !editor.saving,
        );
        let remove = if stored && !editor.saving {
            remove.on_click(move |_, window, cx| {
                let state = std::sync::Arc::clone(&remove_state);
                let weak = remove_this.clone();
                let _ = weak.update(cx, |view, cx| {
                    if let Some(editor) = view.editor_mut(provider) {
                        editor.saving = true;
                        editor.status = None;
                    }
                    cx.notify();
                });
                let task = cx.background_executor().spawn(async move {
                    state
                        .host
                        .keys()
                        .delete(provider)
                        .map_err(|e| e.to_string())?;
                    state.host.reconfigure().map_err(|e| e.to_string())
                });
                window
                    .spawn(cx, async move |cx| {
                        let result = task.await;
                        let _ = cx.update(|window, cx| {
                            let _ = weak.update(cx, |view, cx| {
                                view.finish_remove(provider, result, window, cx)
                            });
                        });
                    })
                    .detach();
            })
        } else {
            remove
        };

        card = card.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(test)
                .child(save)
                .child(remove)
                .child(div().flex_1())
                .child(text(
                    "Test sends one request and saves nothing.",
                    10.0,
                    p.text_tertiary,
                )),
        );
        card = card.child(text(
            format!("{hint}. Saved keys are stored for this Windows user."),
            10.5,
            p.text_tertiary,
        ));
    }

    if let Some(status) = &editor.status {
        let (tone, message) = match status {
            Ok(message) => (BarTone::Success, message.clone()),
            Err(error) => (BarTone::Danger, format::short_error(error)),
        };
        card = card.child(message_bar(p, tone, message, None, None));
    }
    card
}
