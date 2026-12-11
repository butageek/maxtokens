//! The pre-warmed flyout window's view: shared state, the 250 ms tick that
//! notices events / preferences / new readings, and the flyout surface.
//!
//! The window itself is created once (hidden) by `app::boot` and never
//! destroyed; showing/hiding is Win32 (`shell::flyout`). This view only draws
//! and measures itself: `on_prepaint` reports the content height and the shell
//! resizes the client area, so the flyout always fits its content with no
//! scrollbars unless the monitor's work area is smaller.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::base::ElementExt;
use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::flyout::WIDTH;
use maxtokens_logic::prefs::{Layout, Metric};
use maxtokens_logic::update;
use usage_core::model::Provider;

use crate::app::{AppEvent, AppState};
use crate::shell;
use crate::theme::Palette;
use crate::views::{app_bar, empty_state, provider_list, settings_window, update_prompt};

pub struct FlyoutView {
    pub(crate) state: Arc<AppState>,
    pub(crate) focus: FocusHandle,
    pub(crate) scroll: ScrollHandle,
    /// Provider id + window id under the cursor (inline hover detail).
    pub(crate) hovered: Option<(String, String)>,
    /// The compact layout's drill-in provider.
    pub(crate) compact_detail: Option<Provider>,
    refreshing_since: Option<Instant>,
    seen_prefs: u64,
    seen_keys: u64,
    seen_updates: u64,
    last_countdown: Option<Instant>,
    _tick: Task<()>,
    _visibility: Subscription,
}

impl FlyoutView {
    pub fn new(state: Arc<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let scroll = ScrollHandle::new();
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
        // The platform reports WM_SHOWWINDOW/HIDE through this observer. It
        // renders the first frame the moment the Win32 show happens, rather
        // than waiting for the 250 ms tick — the pre-warm's point.
        let this = cx.entity().downgrade();
        let focus_for_visibility = focus.clone();
        let visibility = window.observe_window_visibility(move |visibility, window, cx| {
            if visibility.is_visible() {
                // The root owns Esc. This is GPUI focus, not Win32 activation:
                // a hover-opened passive window stays no-activate.
                window.focus(&focus_for_visibility, cx);
                let _ = this.update(cx, |view, cx| {
                    view.last_countdown = Some(Instant::now());
                    cx.notify();
                });
            }
        });
        Self {
            state,
            focus,
            scroll,
            hovered: None,
            compact_detail: None,
            refreshing_since: None,
            seen_prefs: u64::MAX,
            seen_keys: u64::MAX,
            seen_updates: u64::MAX,
            last_countdown: None,
            _tick: tick,
            _visibility: visibility,
        }
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut dirty = false;
        for _ in 0..64 {
            let Some(event) = self.state.try_recv_event() else {
                break;
            };
            match event {
                AppEvent::FlyoutShown => {
                    self.state.flyout_visible.store(true, Ordering::SeqCst);
                    self.last_countdown = Some(Instant::now());
                    if let Some(flyout) = self.state.flyout.get() {
                        if !flyout.is_passive() {
                            window.activate_window();
                        }
                    }
                    dirty = true;
                }
                AppEvent::FlyoutHidden => {
                    self.state.flyout_visible.store(false, Ordering::SeqCst);
                    self.hovered = None;
                    self.state.flush_prefs();
                }
                AppEvent::OpenFlyout => self.state.open_flyout(),
                AppEvent::OpenSettings => self.open_settings(cx),
                AppEvent::CheckUpdates => update::check_in_background(&self.state.updates),
                AppEvent::InstallUpdate => {
                    if let Err(e) = update::install_in_background(&self.state.updates) {
                        eprintln!("maxtokens: cannot install the update: {e}");
                    }
                }
                AppEvent::ReleasesPage => {
                    if let Err(e) = shell::open_url(update::RELEASES_URL) {
                        eprintln!("maxtokens: cannot open the releases page: {e}");
                    }
                }
                AppEvent::Quit => {
                    self.state.flush_prefs();
                    cx.quit();
                    return;
                }
            }
        }

        let prefs = self.state.prefs_revision();
        if prefs != self.seen_prefs {
            self.seen_prefs = prefs;
            self.state.apply_theme(cx, window.appearance());
            dirty = true;
        }
        let keys = self.state.keys_revision();
        if keys != self.seen_keys {
            self.seen_keys = keys;
            dirty = true;
        }
        let updates = self.state.updates.revision();
        if updates != self.seen_updates {
            self.seen_updates = updates;
            dirty = true;
        }
        if self
            .refreshing_since
            .is_some_and(|started| started.elapsed() > Duration::from_millis(1200))
        {
            self.refreshing_since = None;
            dirty = true;
        }
        self.state.sync_tooltip();
        if self.state.flyout_visible.load(Ordering::SeqCst) {
            let due = self
                .last_countdown
                .is_none_or(|last| last.elapsed() >= Duration::from_secs(1));
            if due {
                self.last_countdown = Some(Instant::now());
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.is_refreshing() {
            return;
        }
        self.state.host.refresh();
        self.refreshing_since = Some(Instant::now());
        self.state.sync_tooltip();
        cx.notify();
    }

    pub(crate) fn is_refreshing(&self) -> bool {
        self.refreshing_since
            .is_some_and(|started| started.elapsed() < Duration::from_millis(1200))
    }

    pub(crate) fn set_metric(&mut self, metric: Metric, cx: &mut Context<Self>) {
        self.state.edit_prefs(|prefs| prefs.metric = metric);
        self.seen_prefs = self.state.prefs_revision();
        cx.notify();
    }

    pub(crate) fn set_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        self.state.edit_prefs(|prefs| prefs.layout = layout);
        self.seen_prefs = self.state.prefs_revision();
        self.compact_detail = None;
        cx.notify();
    }

    pub(crate) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.state.dismiss_flyout();
        settings_window::open(&self.state, cx);
        cx.notify();
    }

    pub(crate) fn set_hover(&mut self, key: Option<(String, String)>, cx: &mut Context<Self>) {
        if self.hovered != key {
            self.hovered = key;
            cx.notify();
        }
    }

    pub(crate) fn clear_hover_if(
        &mut self,
        provider: &str,
        window_id: &str,
        cx: &mut Context<Self>,
    ) {
        if self
            .hovered
            .as_ref()
            .is_some_and(|(p, id)| p == provider && id == window_id)
        {
            self.hovered = None;
            cx.notify();
        }
    }

    pub(crate) fn open_compact_detail(&mut self, provider: Provider, cx: &mut Context<Self>) {
        self.compact_detail = Some(provider);
        cx.notify();
    }

    pub(crate) fn close_compact_detail(&mut self, cx: &mut Context<Self>) {
        self.compact_detail = None;
        cx.notify();
    }

    pub(crate) fn add_key(&mut self, cx: &mut Context<Self>) {
        self.open_settings(cx);
    }
}

impl Render for FlyoutView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefs = self.state.prefs();
        let palette = Palette::resolve(prefs.theme, window.appearance());
        self.state.apply_theme(cx, window.appearance());
        let this = cx.entity().downgrade();

        let readings = self.state.host.readings();
        let first_run = self.state.first_run();
        let body = if first_run {
            empty_state::render(&self.state, &palette, this.clone())
        } else if readings.is_empty() {
            empty_state::waiting(&self.state, &palette)
        } else {
            provider_list::render(self, &palette, &readings, this.clone(), cx)
        };

        let footer = update_prompt::render(&self.state, &palette, this.clone());

        let state_for_measure = Arc::clone(&self.state);
        let surface = div()
            .id("flyout-surface")
            .w(px(WIDTH as f32))
            .flex()
            .flex_col()
            .bg(rgb(palette.surface))
            .border_1()
            .border_color(rgba(palette.stroke))
            .rounded(px(12.0))
            .overflow_hidden()
            .on_prepaint(move |bounds, _window, cx| {
                let height = f64::from(bounds.size.height);
                if let Some(flyout) = state_for_measure.flyout.get().cloned() {
                    // Deferred: resizing a Win32 window from inside prepaint
                    // would feed WM_SIZE back into the frame being measured.
                    cx.defer(move |_| flyout.set_content_height(height));
                }
            })
            .child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(app_bar::render(self, &palette, this.clone()))
                    .child(crate::views::hairline(&palette))
                    .child(body)
                    .when_some(footer, |this, footer| this.child(footer)),
            );

        let focus = self.focus.clone();
        let state = Arc::clone(&self.state);
        let pin_state = Arc::clone(&self.state);
        div()
            .id("flyout-root")
            .size_full()
            .bg(rgb(palette.surface))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .track_focus(&focus)
            .on_key_down(move |event, _window, _cx| {
                if event.keystroke.key == "escape" {
                    state.dismiss_flyout();
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                pin_state.pin_flyout();
                if let Some(flyout) = pin_state.flyout.get() {
                    flyout.set_passive(false);
                    crate::shell::activate(flyout.hwnd());
                }
                let focus = focus.clone();
                window.focus(&focus, cx);
            })
            .child(surface)
    }
}
