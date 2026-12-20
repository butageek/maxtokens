//! The lazy-created, resizable Settings window: a two-pane layout with
//! **Providers**, **Appearance** and **About**.
//!
//! It remembers its position/size in `settings.json`, applies the chosen theme
//! live (macOS-style GPUI window, DWM immersive title bar on Windows) and is
//! the only place a key is typed. The secret never leaves the input field
//! except into `Host::keys()` (Windows Credential Manager).

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Disableable, Selectable, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::flyout::Rect;
use maxtokens_logic::login::LoginEnv;
use maxtokens_logic::prefs::{
    resolve_settings_bounds, Bounds as SavedBounds, Layout, Metric, Theme, SETTINGS_MIN,
};
use maxtokens_logic::update;
use usage_core::keystore::KeyInfo;
use usage_core::model::{AuthKind, Provider};

use crate::app::AppState;
use crate::shell;
use crate::theme::{self, Palette};
use crate::views::key_editor::{self, KeyEditor};
use crate::views::{
    icon_button, local_cli_name, local_cli_signin_hint, message_bar, pill_button, segmented,
    semibold, text, BarTone, SegmentStyle, ICON_CLOSE, ICON_EXTERNAL,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Providers,
    Appearance,
    About,
}

pub struct SettingsView {
    pub(crate) state: Arc<AppState>,
    pub(crate) editors: Vec<KeyEditor>,
    tab: Tab,
    focus: FocusHandle,
    seen_prefs: u64,
    seen_keys: u64,
    seen_updates: u64,
    pub(crate) antigravity_connected: Option<bool>,
    dark: bool,
    last_bounds: Option<SavedBounds>,
    last_bounds_save: Instant,
    _tick: Task<()>,
}

impl SettingsView {
    pub fn new(state: Arc<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editors = Provider::ALL
            .iter()
            .map(|provider| KeyEditor::new(*provider, &state, window, cx))
            .collect();
        let focus = cx.focus_handle();
        let tick = cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let alive = this
                .update_in(cx, |this, window, cx| this.tick(window, cx))
                .is_ok();
            if !alive {
                break;
            }
        });
        let dark = theme::resolved_is_dark(state.prefs().theme, window.appearance());
        if let Some(hwnd) = shell::hwnd_of(window) {
            shell::set_titlebar_theme(hwnd, dark);
        }
        // Give the window a focused element from the start: Tab and typing
        // should work the moment the hidden window is revealed.
        window.focus(&focus, cx);
        Self {
            state,
            editors,
            tab: Tab::Providers,
            focus,
            seen_prefs: u64::MAX,
            seen_keys: u64::MAX,
            seen_updates: u64::MAX,
            antigravity_connected: None,
            dark,
            last_bounds: None,
            last_bounds_save: Instant::now(),
            _tick: tick,
        }
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut dirty = false;
        let prefs = self.state.prefs_revision();
        if prefs != self.seen_prefs {
            self.seen_prefs = prefs;
            self.state.apply_theme(cx, window.appearance());
            self.sync_titlebar(window);
            dirty = true;
        }
        let keys = self.state.keys_revision();
        if keys != self.seen_keys {
            self.seen_keys = keys;
            dirty = true;
        }
        // Discovery only finds a candidate. The CLI owns authentication.
        let connected = self
            .state
            .host
            .readings()
            .into_iter()
            .find(|usage| usage.provider == Provider::Antigravity)
            .and_then(|usage| {
                if usage.error.is_some() {
                    Some(false)
                } else {
                    usage.fetched_at.map(|_| true)
                }
            });
        if connected != self.antigravity_connected {
            self.antigravity_connected = connected;
            dirty = true;
        }
        let updates = self.state.updates.revision();
        if updates != self.seen_updates {
            self.seen_updates = updates;
            dirty = true;
        }
        let dark = theme::resolved_is_dark(self.state.prefs().theme, window.appearance());
        if dark != self.dark {
            self.dark = dark;
            self.state.apply_theme(cx, window.appearance());
            self.sync_titlebar(window);
            dirty = true;
        }
        // Persist the window rectangle at most twice a second; read the true
        // Win32 screen coordinates (only while visible and not minimized) so a
        // top taskbar never introduces workspace-coordinate drift.
        if self.last_bounds_save.elapsed() >= Duration::from_millis(500) {
            if let Some(saved) = shell::hwnd_of(window).and_then(shell::client_bounds_logical) {
                let changed = self.last_bounds.is_none_or(|last| {
                    (last.x - saved.x).abs() > 0.75
                        || (last.y - saved.y).abs() > 0.75
                        || (last.width - saved.width).abs() > 0.75
                        || (last.height - saved.height).abs() > 0.75
                });
                if changed {
                    self.last_bounds = Some(saved);
                    self.last_bounds_save = Instant::now();
                    self.state
                        .edit_prefs(|prefs| prefs.settings_bounds = Some(saved));
                }
            }
        }
        if dirty {
            cx.notify();
        }
    }

    fn sync_titlebar(&self, window: &mut Window) {
        if let Some(hwnd) = shell::hwnd_of(window) {
            shell::set_titlebar_theme(hwnd, self.dark);
        }
    }

    pub(crate) fn editor_mut(&mut self, provider: Provider) -> Option<&mut KeyEditor> {
        self.editors.iter_mut().find(|e| e.provider == provider)
    }

    fn editor(&self, provider: Provider) -> Option<&KeyEditor> {
        self.editors.iter().find(|e| e.provider == provider)
    }

    fn key_info(&self, provider: Provider) -> Option<KeyInfo> {
        self.state
            .keys()
            .into_iter()
            .find(|info| info.provider == provider)
    }

    pub(crate) fn finish_test(
        &mut self,
        provider: Provider,
        result: usage_core::Result<usage_core::model::Usage>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let status = match result {
            Ok(usage) => match usage.error {
                Some(error) => Err(error),
                None if provider.auth_kind() == AuthKind::LocalCli => Ok(format!(
                    "Connected — {} quota windows.",
                    usage.windows.len()
                )),
                None if usage.windows.is_empty() => {
                    Ok("The key works — the provider reported no quota windows.".into())
                }
                None => Ok(format!(
                    "The key works — {} quota windows.",
                    usage.windows.len()
                )),
            },
            Err(error) => Err(error.to_string()),
        };
        if let Some(editor) = self.editor_mut(provider) {
            editor.testing = false;
            editor.status = Some(status);
        }
        cx.notify();
    }

    /// After a local-CLI **Recheck**: the host was rebuilt and the provider's
    /// first reading awaited, so update the credential badge and report the
    /// quota result (or the exact login error).
    pub(crate) fn finish_recheck(
        &mut self,
        provider: Provider,
        result: Result<usage_core::model::Usage, String>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.refresh_keys();
        let status = match result {
            Ok(usage) => match usage.error {
                Some(error) => Err(error),
                None if usage.windows.is_empty() => Ok(format!(
                    "Connected — {} login found.",
                    local_cli_name(provider)
                )),
                None => Ok(format!(
                    "Connected — {} quota windows.",
                    usage.windows.len()
                )),
            },
            Err(error) => Err(error),
        };
        if let Some(editor) = self.editor_mut(provider) {
            editor.saving = false;
            editor.status = Some(status);
        }
        cx.notify();
    }

    /// After auto-detecting a local-CLI login location: the host has been
    /// rebuilt against the detected home, so refresh the badge and report
    /// whether a usable login is there now.
    pub(crate) fn finish_detect(
        &mut self,
        provider: Provider,
        env: LoginEnv,
        result: Result<(), String>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.refresh_keys();
        self.state.host.refresh();
        let connected = self
            .state
            .keys()
            .into_iter()
            .any(|info| info.provider == provider && info.local_ready);
        let label = env.label();
        let name = local_cli_name(provider);
        let status = match result {
            Ok(()) if connected && provider == Provider::Antigravity => {
                Ok(format!("{label} — using `agy usage --json` for quota."))
            }
            Ok(()) if connected => Ok(format!("{label} — {name} login found.")),
            Ok(()) => Err(format!(
                "{label} — no {name} login found there. {} then Recheck.",
                local_cli_signin_hint(provider)
            )),
            Err(error) => Err(format!("{label}: {error}")),
        };
        if let Some(editor) = self.editor_mut(provider) {
            editor.detecting = false;
            editor.status = Some(status);
        }
        cx.notify();
    }

    pub(crate) fn finish_save(
        &mut self,
        provider: Provider,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => {
                self.state.refresh_keys();
                self.state.host.refresh();
                if let Some(editor) = self.editor_mut(provider) {
                    editor.saving = false;
                    editor.status = Some(Ok("Saved to Windows Credential Manager.".into()));
                    let input = editor.input.clone();
                    input.update(cx, |state, cx| state.set_value("", window, cx));
                }
            }
            Err(error) => {
                if let Some(editor) = self.editor_mut(provider) {
                    editor.saving = false;
                    editor.status = Some(Err(error));
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn finish_remove(
        &mut self,
        provider: Provider,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => {
                self.state.refresh_keys();
                self.state.host.refresh();
                if let Some(editor) = self.editor_mut(provider) {
                    editor.saving = false;
                    editor.status = Some(Ok("Removed the saved key.".into()));
                    let input = editor.input.clone();
                    input.update(cx, |state, cx| state.set_value("", window, cx));
                }
            }
            Err(error) => {
                if let Some(editor) = self.editor_mut(provider) {
                    editor.saving = false;
                    editor.status = Some(Err(error));
                }
            }
        }
        cx.notify();
    }

    fn set_theme(&mut self, theme: Theme, window: &mut Window, cx: &mut Context<Self>) {
        self.state.edit_prefs(|prefs| prefs.theme = theme);
        self.dark = theme::resolved_is_dark(self.state.prefs().theme, window.appearance());
        self.state.apply_theme(cx, window.appearance());
        self.sync_titlebar(window);
        self.seen_prefs = self.state.prefs_revision();
        cx.notify();
    }

    fn set_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        self.state.edit_prefs(|prefs| prefs.layout = layout);
        self.seen_prefs = self.state.prefs_revision();
        cx.notify();
    }

    fn set_metric(&mut self, metric: Metric, cx: &mut Context<Self>) {
        self.state.edit_prefs(|prefs| prefs.metric = metric);
        self.seen_prefs = self.state.prefs_revision();
        cx.notify();
    }
}

fn nav_item(
    p: &Palette,
    id: &'static str,
    label: &'static str,
    active: bool,
    this: WeakEntity<SettingsView>,
    tab: Tab,
) -> Button {
    Button::new(id)
        .ghost()
        .selected(active)
        .xsmall()
        .w_full()
        .h(px(30.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .when(active, |this| this.bg(rgb(p.segment_active)))
        .child(
            div()
                .w_full()
                .text_size(px(12.0))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(rgb(if active {
                    p.text_primary
                } else {
                    p.text_secondary
                }))
                .child(label),
        )
        .on_click(move |_, _window, cx| {
            let _ = this.update(cx, |view, cx| {
                view.tab = tab;
                cx.notify();
            });
        })
}

fn section_title(p: &Palette, title: &str, description: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(17.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(p.text_primary))
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(rgb(p.text_secondary))
                .child(description.to_string()),
        )
}

fn option_card(
    p: &Palette,
    id: &'static str,
    title: &'static str,
    caption: &'static str,
    active: bool,
    preview: AnyElement,
) -> Stateful<Div> {
    let hover = p.hover;
    let border = if active {
        rgb(p.primary)
    } else {
        rgba(p.stroke)
    };
    let card = div()
        .id(id)
        .flex_1()
        .rounded(px(8.0))
        .border_1()
        .border_color(border)
        .bg(rgb(p.surface_card))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .cursor_pointer()
        .hover(move |this| this.bg(rgba(hover)))
        .child(preview)
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(p.text_primary))
                .child(title),
        )
        .child(
            div()
                .text_size(px(10.5))
                .text_color(rgb(p.text_secondary))
                .child(caption),
        );
    let _ = active;
    card
}

fn preview_swatch(p: &Palette, theme: Theme) -> AnyElement {
    match theme {
        Theme::System => div()
            .flex()
            .gap(px(3.0))
            .h(px(22.0))
            .child(
                div()
                    .size(px(22.0))
                    .rounded(px(4.0))
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgba(p.stroke_strong)),
            )
            .child(
                div()
                    .size(px(22.0))
                    .rounded(px(4.0))
                    .bg(rgb(0x191919))
                    .border_1()
                    .border_color(rgba(p.stroke_strong)),
            )
            .into_any_element(),
        Theme::Light => div()
            .size(px(22.0))
            .rounded(px(4.0))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgba(p.stroke_strong))
            .into_any_element(),
        Theme::Dark => div()
            .size(px(22.0))
            .rounded(px(4.0))
            .bg(rgb(0x191919))
            .border_1()
            .border_color(rgba(p.stroke_strong))
            .into_any_element(),
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefs = self.state.prefs();
        let p = Palette::resolve(prefs.theme, window.appearance());
        self.state.apply_theme(cx, window.appearance());
        let this = cx.entity().downgrade();

        let close = icon_button(
            "settings-close",
            "Close",
            ICON_CLOSE,
            p.text_secondary,
            26.0,
        )
        .on_click(|_, window, _| {
            window.remove_window();
        });

        let title_bar = div()
            .w_full()
            .h(px(40.0))
            .flex()
            .items_center()
            .px(px(12.0))
            .gap(px(8.0))
            .bg(rgb(p.surface))
            .border_b_1()
            .border_color(rgba(p.stroke))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        if let Some(hwnd) = shell::hwnd_of(window) {
                            shell::start_drag(hwnd);
                        }
                    })
                    .child(semibold("MaxTokens settings", 12.5, p.text_primary)),
            )
            .child(close);

        let nav = div()
            .flex_none()
            .w(px(172.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(10.0))
            .bg(rgb(p.shell))
            .border_r_1()
            .border_color(rgba(p.stroke))
            .child(nav_item(
                &p,
                "nav-providers",
                "Providers",
                self.tab == Tab::Providers,
                this.clone(),
                Tab::Providers,
            ))
            .child(nav_item(
                &p,
                "nav-appearance",
                "Appearance",
                self.tab == Tab::Appearance,
                this.clone(),
                Tab::Appearance,
            ))
            .child(nav_item(
                &p,
                "nav-about",
                "About",
                self.tab == Tab::About,
                this.clone(),
                Tab::About,
            ));

        let content = match self.tab {
            Tab::Providers => self.providers_page(&p, this.clone(), cx),
            Tab::Appearance => self.appearance_page(&p, this.clone()),
            Tab::About => self.about_page(&p, this.clone(), cx),
        };

        let main = div()
            .id("settings-main")
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .max_w(px(680.0))
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(content),
            );

        let focus = self.focus.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(p.surface))
            .text_color(rgb(p.text_primary))
            .track_focus(&focus)
            .child(title_bar)
            .child(div().flex_1().min_h(px(0.0)).flex().child(nav).child(main))
    }
}

impl SettingsView {
    fn providers_page(
        &self,
        p: &Palette,
        this: WeakEntity<SettingsView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut page = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(section_title(
                p,
                "Providers",
                "Environment variables take priority over saved keys in Windows Credential Manager. Codex uses your local login. Antigravity uses the official agy CLI.",
            ));
        if let Some(error) = self.state.keys_error() {
            page = page.child(message_bar(
                p,
                BarTone::Danger,
                error,
                Some("The fields below may not reflect the saved keys.".into()),
                None,
            ));
        }
        for provider in Provider::ALL {
            if let Some(editor) = self.editor(provider) {
                let info = self.key_info(provider);
                page = page.child(key_editor::render(
                    editor,
                    p,
                    info.as_ref(),
                    this.clone(),
                    self,
                    cx,
                ));
            }
        }
        page.child(text(
            "Test sends one request with the pasted key and saves nothing. Save writes the key for this Windows user and restarts that provider's polling. Choose Windows or WSL for local logins. MaxTokens reads Codex auth.json. The official agy CLI handles Antigravity sign-in and refresh.",
            10.5,
            p.text_tertiary,
        ))
        .into_any_element()
    }

    fn appearance_page(&self, p: &Palette, this: WeakEntity<SettingsView>) -> AnyElement {
        let prefs = self.state.prefs();
        let mut theme_cards = div().flex().gap(px(8.0));
        for theme in [Theme::System, Theme::Light, Theme::Dark] {
            let title = match theme {
                Theme::System => "System",
                Theme::Light => "Light",
                Theme::Dark => "Dark",
            };
            let caption = match theme {
                Theme::System => "Follow Windows",
                Theme::Light => "Flat paper",
                Theme::Dark => "Matte dark",
            };
            let weak = this.clone();
            let card = option_card(
                p,
                match theme {
                    Theme::System => "theme-system",
                    Theme::Light => "theme-light",
                    Theme::Dark => "theme-dark",
                },
                title,
                caption,
                prefs.theme == theme,
                preview_swatch(p, theme),
            )
            .on_click(move |_, window, cx| {
                let _ = weak.update(cx, |view, cx| view.set_theme(theme, window, cx));
            });
            theme_cards = theme_cards.child(card);
        }

        let layout = segmented(
            p,
            "settings-layout",
            &[
                ("Detailed", prefs.layout == Layout::Detailed),
                ("Compact", prefs.layout == Layout::Compact),
            ],
            SegmentStyle::STANDARD,
            {
                let weak = this.clone();
                move |index, _window, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        view.set_layout(
                            if index == 0 {
                                Layout::Detailed
                            } else {
                                Layout::Compact
                            },
                            cx,
                        )
                    });
                }
            },
        );

        let metric = segmented(
            p,
            "settings-metric",
            &[
                ("Left", prefs.metric == Metric::Left),
                ("Used", prefs.metric == Metric::Used),
            ],
            SegmentStyle::STANDARD,
            {
                let weak = this.clone();
                move |index, _window, cx| {
                    let _ = weak.update(cx, |view, cx| {
                        view.set_metric(
                            if index == 0 {
                                Metric::Left
                            } else {
                                Metric::Used
                            },
                            cx,
                        )
                    });
                }
            },
        );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(section_title(
                p,
                "Appearance",
                "Live across the flyout, this window and the native title bar.",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(semibold("Theme", 12.0, p.text_primary))
                    .child(theme_cards),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(semibold("Flyout layout", 12.0, p.text_primary))
                    .child(layout),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(semibold("Quota percentage", 12.0, p.text_primary))
                    .child(metric),
            )
            .into_any_element()
    }

    fn about_page(
        &self,
        p: &Palette,
        _this: WeakEntity<SettingsView>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = update::view(&self.state.updates.state());
        let mut page = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(section_title(
                p,
                "About",
                "MaxTokens — your AI coding-plan quotas at a glance.",
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(img("icon.png").size(px(44.0)).rounded(px(10.0)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(semibold(
                                format!("MaxTokens v{}", update::CURRENT),
                                13.0,
                                p.text_primary,
                            ))
                            .child(text(
                                "A native Rust + GPUI tray app. No WebView, no Node runtime.",
                                11.0,
                                p.text_secondary,
                            )),
                    ),
            );

        let mut actions = div().flex().items_center().gap(px(6.0));
        let check_state = Arc::clone(&self.state);
        actions = actions.child(
            pill_button("about-check", "Check for updates", false).on_click(
                move |_, _window, _cx| {
                    update::check_in_background(&check_state.updates);
                },
            ),
        );
        if let Some((label, enabled)) = &view.install {
            let install_state = Arc::clone(&self.state);
            let button = pill_button("about-install", label.clone(), true)
                .disabled(!*enabled)
                .on_click(move |_, _window, _cx| {
                    if let Err(e) = update::install_in_background(&install_state.updates) {
                        eprintln!("maxtokens: cannot install the update: {e}");
                    }
                });
            actions = actions.child(button);
        }
        actions = actions.child(
            Button::new("about-releases")
                .ghost()
                .xsmall()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(12.0))
                        .text_color(rgb(p.text_primary))
                        .child(
                            svg()
                                .data(ICON_EXTERNAL)
                                .size(px(12.0))
                                .text_color(rgb(p.text_tertiary)),
                        )
                        .child("GitHub Releases"),
                )
                .on_click(move |_, _window, _cx| {
                    if let Err(e) = shell::open_url(update::RELEASES_URL) {
                        eprintln!("maxtokens: cannot open the releases page: {e}");
                    }
                }),
        );
        page = page.child(actions);

        if let Some(status) = view.status {
            let tone = match view.state {
                "failed" | "install_failed" => BarTone::Danger,
                "available" => BarTone::Info,
                "installing" | "checking" => BarTone::Caution,
                _ => BarTone::Success,
            };
            page = page.child(message_bar(p, tone, status, None, None));
        }
        page.child(
            div()
                .w_full()
                .pt(px(8.0))
                .border_t_1()
                .border_color(rgba(p.stroke))
                .child(
                    text(
                        "MIT licensed. Keys live in Windows Credential Manager, never in this app's files.",
                        10.0,
                        p.text_tertiary,
                    ),
                ),
        )
        .into_any_element()
    }
}

/// Opens Settings, or brings an existing one to the foreground.
pub fn open(state: &Arc<AppState>, cx: &mut App) {
    {
        let mut slot = state
            .settings_window
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(handle) = *slot {
            let activated = handle
                .update(cx, |_, window, _| {
                    if let Some(hwnd) = shell::hwnd_of(window) {
                        shell::restore_and_activate(hwnd);
                    }
                })
                .is_ok();
            if activated {
                return;
            }
            *slot = None;
        }
    }
    if state
        .settings_opening
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }

    let prefs = state.prefs();
    let (cursor_x, cursor_y) = shell::cursor_pos();
    let scale = shell::scale_at(cursor_x as i32, cursor_y as i32);
    let work = shell::work_area_at(cursor_x as i32, cursor_y as i32).unwrap_or(Rect {
        x: 0,
        y: 0,
        w: (1920.0 * scale) as i32,
        h: (1040.0 * scale) as i32,
    });
    let target = resolve_settings_bounds(prefs.settings_bounds, work, scale);
    let bounds = WindowBounds::Windowed(Bounds::new(
        point(px(target.x as f32), px(target.y as f32)),
        size(px(target.width as f32), px(target.height as f32)),
    ));
    let state_for_view = Arc::clone(state);
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(bounds),
            titlebar: Some(TitlebarOptions {
                title: Some("MaxTokens settings".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            focus: false,
            show: false,
            kind: WindowKind::Normal,
            is_movable: true,
            is_resizable: true,
            is_minimizable: true,
            window_min_size: Some(size(px(SETTINGS_MIN.0 as f32), px(SETTINGS_MIN.1 as f32))),
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        },
        move |window, cx| {
            // Position the hidden HWND directly in screen coordinates before the
            // first paint so GPUI renders at the target monitor's DPI and size.
            if let Some(hwnd) = shell::hwnd_of(window) {
                shell::place_normal_window(hwnd, target, scale, false);
                window.bounds_changed(cx);
            }
            window.refresh();
            cx.new(|cx| SettingsView::new(state_for_view, window, cx))
        },
    );
    let state_for_handle = Arc::clone(state);
    cx.spawn(async move |cx| {
        match opening.await {
            Ok(handle) => {
                let handle: AnyWindowHandle = handle.into();
                *state_for_handle
                    .settings_window
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(handle);
                // Give the hidden window one frame to paint, then show and
                // focus it via SetWindowPos (never `window.activate_window()`,
                // which applies gpui-pre's workspace-offset `initial_placement`).
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let _ = handle.update(cx, |_, window, cx| {
                    if let Some(hwnd) = shell::hwnd_of(window) {
                        shell::set_titlebar_theme(
                            hwnd,
                            theme::resolved_is_dark(
                                state_for_handle.prefs().theme,
                                window.appearance(),
                            ),
                        );
                        shell::place_normal_window(hwnd, target, scale, true);
                        shell::restore_and_activate(hwnd);
                        window.bounds_changed(cx);
                        window.refresh();
                    }
                });
                state_for_handle
                    .settings_opening
                    .store(false, std::sync::atomic::Ordering::SeqCst);
            }
            Err(e) => {
                state_for_handle
                    .settings_opening
                    .store(false, std::sync::atomic::Ordering::SeqCst);
                eprintln!("maxtokens: cannot open Settings: {e}");
            }
        }
    })
    .detach();
}
