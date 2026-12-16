//! One provider's credential editor inside Settings → Providers.
//!
//! Input, Test (one request off the UI thread, nothing saved), Save (Windows
//! Credential Manager + `Host::reconfigure`), Remove. An environment variable
//! wins over the store, so the field disappears and the badge says which
//! variable to clear instead. Codex (`AuthKind::LocalCli`) has no input at
//! all: it shows the local CLI login state with Test/Recheck actions.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::format;
use maxtokens_logic::login::{self, LoginEnv};
use usage_core::keystore::{self, KeyInfo};
use usage_core::model::{AuthKind, Provider};

use crate::theme::Palette;
use crate::views::{
    local_cli_credential_file, local_cli_location_name, local_cli_name, local_cli_signin_hint,
    message_bar, pill_button, segmented, tag, text, BarTone, SegmentStyle,
};

use super::settings_window::SettingsView;

pub struct KeyEditor {
    pub provider: Provider,
    pub input: Entity<InputState>,
    pub testing: bool,
    pub saving: bool,
    pub detecting: bool,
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
            detecting: false,
            status: None,
            _input_sub: input_sub,
        }
    }

    fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }
}

fn outline_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Button {
    let label: SharedString = label.into();
    let mut button = Button::new(id)
        .outline()
        .xsmall()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .disabled(!enabled)
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        );
    if enabled {
        button = button.cursor_pointer();
    }
    button
}

fn remove_button(p: &Palette, id: impl Into<ElementId>, enabled: bool) -> Button {
    let ink = if enabled {
        p.danger_fg
    } else {
        p.text_disabled
    };
    let mut button = Button::new(id)
        .ghost()
        .xsmall()
        .h(px(26.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .disabled(!enabled)
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(ink))
                .child("Remove"),
        );
    if enabled {
        button = button.cursor_pointer();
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
    let auth_kind = info
        .map(|info| info.auth_kind)
        .unwrap_or_else(|| provider.auth_kind());
    let local_ready = info.is_some_and(|info| info.local_ready);
    let from_env = info.is_some_and(|info| info.from_env);
    let stored = info.is_some_and(|info| info.stored);
    let key_var = info
        .and_then(|info| info.key_var)
        .or_else(|| usage_core::keys::key_var(provider));
    let hint = info
        .map(|info| info.hint)
        .unwrap_or_else(|| usage_core::keys::key_source(provider));
    let saved_login_path = if auth_kind == AuthKind::LocalCli {
        view.state
            .prefs()
            .login_path(provider.id())
            .map(|path| path.to_string_lossy().into_owned())
    } else {
        None
    };
    let effective_login_path = if auth_kind == AuthKind::LocalCli {
        view.state
            .host
            .login_home(provider)
            .map(|path| path.to_string_lossy().into_owned())
    } else {
        None
    };
    let selected_env = saved_login_path
        .as_deref()
        .or(effective_login_path.as_deref())
        .map(LoginEnv::from_path);
    let subtitle = if auth_kind == AuthKind::LocalCli {
        match selected_env {
            Some(env) => format!("{} · {} (read-only)", env.label(), local_cli_name(provider)),
            None => format!("{} (read-only)", local_cli_name(provider)),
        }
    } else {
        format!(
            "{} · Windows Credential Manager",
            key_var.unwrap_or_default()
        )
    };

    let mut header = div()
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
                        .child(subtitle),
                ),
        );
    if auth_kind == AuthKind::LocalCli {
        header = header.child(if local_ready {
            tag("connected", p.success_bg, p.success_fg, None)
        } else {
            tag("not signed in", p.surface_muted, p.text_secondary, None)
        });
    } else if from_env {
        header = header.child(tag("environment", p.brand_tint, p.primary, None));
    } else if stored {
        header = header.child(tag("saved", p.success_bg, p.success_fg, None));
    } else {
        header = header.child(tag("not set", p.surface_muted, p.text_secondary, None));
    }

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
        .child(header);

    if auth_kind == AuthKind::LocalCli {
        card = local_cli_card(
            card,
            editor,
            p,
            this.clone(),
            view,
            selected_env,
            effective_login_path,
        );
    } else if from_env {
        card = card.child(message_bar(
            p,
            BarTone::Info,
            format!("Set by {}", key_var.unwrap_or_default()),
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
            ("key-test", editor.input.entity_id()),
            if editor.testing { "Testing…" } else { "Test" },
            can_test,
        )
        .on_click(move |_, window, cx| {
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
        });

        let save_this = this.clone();
        let save_state = std::sync::Arc::clone(&view.state);
        let save_raw = raw.clone();
        let save = pill_button(
            ("key-save", editor.input.entity_id()),
            if editor.saving {
                "Saving…"
            } else if stored {
                "Replace key"
            } else {
                "Save"
            },
            true,
        )
        .disabled(!can_save)
        .on_click(move |_, window, cx| {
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
        });

        let remove_this = this.clone();
        let remove_state = std::sync::Arc::clone(&view.state);
        let remove = remove_button(
            p,
            ("key-remove", editor.input.entity_id()),
            stored && !editor.saving,
        )
        .on_click(move |_, window, cx| {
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
        });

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

fn begin_detect(
    provider: Provider,
    env: LoginEnv,
    state: std::sync::Arc<crate::app::AppState>,
    weak: WeakEntity<SettingsView>,
    window: &mut Window,
    cx: &mut App,
) {
    let _ = weak.update(cx, |view, cx| {
        if let Some(editor) = view.editor_mut(provider) {
            editor.detecting = true;
            editor.status = None;
        }
        cx.notify();
    });
    let task = cx.background_executor().spawn(async move {
        let result = login::detect(provider, env).and_then(|path| {
            let path = path.to_string_lossy().into_owned();
            state.set_login_path(provider, Some(&path))
        });
        (env, result)
    });
    window
        .spawn(cx, async move |cx| {
            let (env, result) = task.await;
            let _ = cx.update(|window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.finish_detect(provider, env, result, window, cx)
                });
            });
        })
        .detach();
}

/// The body of a local-CLI provider's card (Codex / Antigravity): the login
/// is read read-only from the selected environment's folder. **Test** fetches
/// the quota once through that login; **Recheck** re-reads it after
/// reconfiguring the host (e.g. right after signing in again).
fn local_cli_card(
    mut card: Div,
    editor: &KeyEditor,
    p: &Palette,
    this: WeakEntity<SettingsView>,
    view: &SettingsView,
    selected_env: Option<LoginEnv>,
    effective_path: Option<String>,
) -> Div {
    let provider = editor.provider;
    let busy = editor.testing || editor.saving || editor.detecting;

    let selector_this = this.clone();
    let selector_state = std::sync::Arc::clone(&view.state);
    let selector_id = match provider {
        Provider::Antigravity => "antigravity-login-env",
        _ => "codex-login-env",
    };
    let selector = segmented(
        p,
        selector_id,
        &[
            (
                LoginEnv::Windows.label(),
                selected_env == Some(LoginEnv::Windows),
            ),
            (LoginEnv::Wsl.label(), selected_env == Some(LoginEnv::Wsl)),
        ],
        SegmentStyle::STANDARD,
        move |index, window, cx| {
            if busy {
                return;
            }
            let env = if index == 0 {
                LoginEnv::Windows
            } else {
                LoginEnv::Wsl
            };
            begin_detect(
                provider,
                env,
                std::sync::Arc::clone(&selector_state),
                selector_this.clone(),
                window,
                cx,
            );
        },
    );
    let location = if editor.detecting {
        format!("Detecting {}…", local_cli_location_name(provider))
    } else {
        match (selected_env, effective_path.as_deref()) {
            (Some(env), Some(path)) => format!("Using {}: {path}", env.label()),
            (_, Some(path)) => format!("Using: {path}"),
            _ => format!("No {} detected.", local_cli_location_name(provider)),
        }
    };
    card = card.child(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(text("Login location", 10.5, p.text_secondary))
            .child(selector)
            .child(text(location, 10.5, p.text_tertiary))
            .child(text(
                format!(
                    "Choose Windows or WSL; MaxTokens detects that environment's {} automatically.",
                    local_cli_location_name(provider)
                ),
                10.0,
                p.text_tertiary,
            )),
    );

    let test_this = this.clone();
    let test_state = std::sync::Arc::clone(&view.state);
    let test = outline_button(
        ("key-test", editor.input.entity_id()),
        if editor.testing { "Testing…" } else { "Test" },
        !busy,
    )
    .on_click(move |_, window, cx| {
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
            .spawn(async move { state.host.test_key(provider, "") });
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
    });

    let recheck_this = this.clone();
    let recheck_state = std::sync::Arc::clone(&view.state);
    let recheck = pill_button(
        ("key-recheck", editor.input.entity_id()),
        if editor.saving {
            "Rechecking…"
        } else {
            "Recheck"
        },
        true,
    )
    .disabled(busy)
    .on_click(move |_, window, cx| {
        let state = std::sync::Arc::clone(&recheck_state);
        let weak = recheck_this.clone();
        let _ = weak.update(cx, |view, cx| {
            if let Some(editor) = view.editor_mut(provider) {
                editor.saving = true;
                editor.status = None;
            }
            cx.notify();
        });
        let task = cx.background_executor().spawn(async move {
            state.host.reconfigure().map_err(|e| e.to_string())?;
            state.host.refresh();
            Ok::<(), String>(())
        });
        window
            .spawn(cx, async move |cx| {
                let result = task.await;
                let _ = cx.update(|window, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        view.finish_recheck(provider, result, window, cx)
                    });
                });
            })
            .detach();
    });

    card.child(
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(test)
            .child(recheck)
            .child(div().flex_1())
            .child(text(
                format!(
                    "Read-only: MaxTokens never refreshes or rewrites {}.",
                    local_cli_credential_file(provider)
                ),
                10.0,
                p.text_tertiary,
            )),
    )
    .child(text(
        format!(
            "Uses your {} login (read-only). {} if you are not signed in, then Recheck.",
            local_cli_name(provider),
            local_cli_signin_hint(provider)
        ),
        10.5,
        p.text_tertiary,
    ))
}
