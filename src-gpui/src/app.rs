//! GPUI application boot and the shared state every view reads.
//!
//! Architecture follows `Ray-lea/Argus`:
//! * One pre-warmed hidden GPUI flyout window (`WindowKind::PopUp`), whose
//!   `HWND` also owns the native Win32 tray icon via `SetWindowSubclass`.
//! * All mutating Win32 flyout calls (`place`, `set_alpha`, `activate`, `hide`)
//!   run exclusively on GPUI's main UI thread in `FlyoutView`, woken in < 1 ms
//!   via `async-channel`.
//! * Polling stays in `usage-core`'s `Scheduler` threads; the 1 s reset
//!   countdown only notifies while the flyout is visible.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use gpui_kit::*;
use maxtokens_logic::flyout::WIDTH;
use maxtokens_logic::host::{self, Host};
use maxtokens_logic::prefs::Prefs;
use maxtokens_logic::update::{self, Updater};
use std::collections::HashMap;
use std::path::PathBuf;
use usage_core::keystore::{self, CredentialStore, KeyInfo};
use usage_core::model::{AuthKind, Provider};
use usage_core::providers::{antigravity, codex};

use crate::shell;
use crate::shell::flyout::FlyoutWindow;
use crate::shell::single_instance::FLYOUT_TITLE;
use crate::shell::tray::{TrayHandle, TrayRuntime};
use crate::shell::watchdog::{self, WatchdogEvent};
use crate::theme;
use crate::views::flyout_window::FlyoutView;

/// Cross-thread wake-ups from the tray, watchdog, and single-instance handover,
/// handled exclusively on GPUI's main UI thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    ShowFlyout { focus: bool },
    HideFlyout,
    PinFlyout,
    OpenSettings,
    CheckUpdates,
    InstallUpdate,
    ReleasesPage,
    Quit,
}

/// Everything below the views. Cheap to clone through `Arc`.
pub struct AppState {
    pub host: Arc<Host>,
    pub updates: Arc<Updater>,
    pub tray: OnceLock<TrayHandle>,
    pub watchdog_tx: Sender<WatchdogEvent>,
    prefs: Mutex<Prefs>,
    prefs_revision: AtomicU64,
    keys: Mutex<Vec<KeyInfo>>,
    keys_error: Mutex<Option<String>>,
    keys_revision: AtomicU64,
    pub events_rx: async_channel::Receiver<AppEvent>,
    pub flyout: OnceLock<Arc<FlyoutWindow>>,
    pub flyout_visible: AtomicBool,
    pub settings_window: Mutex<Option<AnyWindowHandle>>,
    pub settings_opening: AtomicBool,
    last_tooltip: Mutex<String>,
    dark: AtomicBool,
}

/// The settings view's per-provider credential state: environment first,
/// then the store, plus each local-CLI provider's login against the host's
/// resolved login home (never the developer's machine beyond that home).
fn load_infos(host: &Host) -> Result<Vec<KeyInfo>, usage_core::Error> {
    keystore::infos_with_local(host.keys(), usage_core::keys::from_env, |p| {
        p.auth_kind() == AuthKind::LocalCli
            && host
                .login_home(p)
                .is_some_and(|home| usage_core::providers::has_local_login(p, &home))
    })
}

impl AppState {
    fn new(
        host: Arc<Host>,
        updates: Arc<Updater>,
        watchdog_tx: Sender<WatchdogEvent>,
        events_rx: async_channel::Receiver<AppEvent>,
        prefs: Prefs,
    ) -> Arc<AppState> {
        let (keys, keys_error) = match load_infos(&host) {
            Ok(infos) => (infos, None),
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        Arc::new(AppState {
            host,
            updates,
            tray: OnceLock::new(),
            watchdog_tx,
            prefs: Mutex::new(prefs),
            prefs_revision: AtomicU64::new(0),
            keys: Mutex::new(keys),
            keys_error: Mutex::new(keys_error),
            keys_revision: AtomicU64::new(0),
            events_rx,
            flyout: OnceLock::new(),
            flyout_visible: AtomicBool::new(false),
            settings_window: Mutex::new(None),
            settings_opening: AtomicBool::new(false),
            last_tooltip: Mutex::new(String::new()),
            dark: AtomicBool::new(false),
        })
    }

    pub fn prefs(&self) -> Prefs {
        self.prefs.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn prefs_revision(&self) -> u64 {
        self.prefs_revision.load(Ordering::SeqCst)
    }

    pub fn set_prefs(&self, prefs: Prefs) {
        *self.prefs.lock().unwrap_or_else(|e| e.into_inner()) = prefs.clone();
        self.prefs_revision.fetch_add(1, Ordering::SeqCst);
        if let Err(e) = prefs.save() {
            eprintln!("maxtokens: cannot save settings.json: {e}");
        }
    }

    pub fn edit_prefs(&self, edit: impl FnOnce(&mut Prefs)) {
        let mut prefs = self.prefs();
        edit(&mut prefs);
        self.set_prefs(prefs);
    }

    /// Persists a manual local-CLI login location and rebuilds the host's
    /// polling jobs against it. A blank `path` clears the override and falls
    /// back to standard discovery.
    pub fn set_login_path(&self, provider: Provider, path: Option<&str>) -> Result<(), String> {
        if provider.auth_kind() != AuthKind::LocalCli {
            return Err(format!(
                "{}: manual login locations are not supported for this provider",
                provider.id()
            ));
        }
        let raw = path.map(str::trim).filter(|p| !p.is_empty());
        let override_path = raw.map(PathBuf::from);
        let home = match provider {
            Provider::Codex => codex::resolve_home_with_override(override_path.as_deref()),
            Provider::Antigravity => {
                antigravity::resolve_home_with_override(override_path.as_deref())
            }
            _ => None,
        };
        self.host
            .set_login_home(provider, home)
            .map_err(|e| e.to_string())?;
        self.edit_prefs(|prefs| prefs.set_login_path(provider.id(), path));
        self.host.refresh();
        Ok(())
    }

    /// Persists the current in-memory preferences.
    pub fn flush_prefs(&self) {
        if let Err(e) = self.prefs().save() {
            eprintln!("maxtokens: cannot save settings.json: {e}");
        }
    }

    pub fn keys(&self) -> Vec<KeyInfo> {
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn keys_error(&self) -> Option<String> {
        self.keys_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn keys_revision(&self) -> u64 {
        self.keys_revision.load(Ordering::SeqCst)
    }

    /// Re-reads the credential store (presence only; never the key) and asks
    /// the views to re-render.
    pub fn refresh_keys(&self) {
        match load_infos(&self.host) {
            Ok(infos) => {
                *self.keys.lock().unwrap_or_else(|e| e.into_inner()) = infos;
                *self.keys_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
            Err(e) => {
                *self.keys_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
            }
        }
        self.keys_revision.fetch_add(1, Ordering::SeqCst);
    }

    pub fn dismiss_flyout(&self) {
        let _ = self.watchdog_tx.send(WatchdogEvent::Dismiss);
    }

    pub fn open_flyout(&self) {
        let _ = self.watchdog_tx.send(WatchdogEvent::Open);
    }

    pub fn pin_flyout(&self) {
        let _ = self.watchdog_tx.send(WatchdogEvent::Pin);
    }

    pub fn first_run(&self) -> bool {
        self.keys()
            .iter()
            .all(|info| !info.from_env && !info.stored && !info.local_ready)
    }

    /// Reads the scheduler and updates the tray tooltip if the text moved.
    pub fn sync_tooltip(&self) {
        let Some(tray) = self.tray.get() else {
            return;
        };
        let tip = host::tooltip(&self.host.readings(), self.host.startup_error.as_deref());
        {
            let mut last = self.last_tooltip.lock().unwrap_or_else(|e| e.into_inner());
            if *last == tip {
                return;
            }
            *last = tip.clone();
        }
        tray.set_tooltip(tip);
    }

    /// Applies the component theme when the resolved light/dark mode changes.
    pub fn apply_theme(&self, cx: &mut App, appearance: WindowAppearance) -> bool {
        let dark = theme::resolved_is_dark(self.prefs().theme, appearance);
        if self.dark.swap(dark, Ordering::SeqCst) != dark {
            theme::apply_component_theme(cx, dark);
            true
        } else {
            false
        }
    }
}

/// Asset source: the app icon (About/empty state) and the tray silhouette,
/// with GPUI Component's bundled icons as the fallback for anything else.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "icon.png" => Ok(Some(Cow::Borrowed(include_bytes!("../../assets/icon.png")))),
            "tray.png" => Ok(Some(Cow::Borrowed(include_bytes!("../../assets/tray.png")))),
            "antigravity.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../assets/antigravity.svg"
            )))),
            _ => AssetSource::load(&gpui_kit::assets::Assets, path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = AssetSource::list(&gpui_kit::assets::Assets, path)?;
        if path.is_empty() || "icon.png".starts_with(path) {
            paths.push("icon.png".into());
        }
        if path.is_empty() || "tray.png".starts_with(path) {
            paths.push("tray.png".into());
        }
        if path.is_empty() || "antigravity.svg".starts_with(path) {
            paths.push("antigravity.svg".into());
        }
        Ok(paths)
    }
}

/// The whole app: GPUI loop (which attaches the tray to the pre-warmed flyout
/// HWND), then removes the tray icon on the way out.
pub fn run(force_open: bool) -> Result<(), String> {
    let prefs = Prefs::load();
    let mut homes = HashMap::new();
    for provider in [Provider::Codex, Provider::Antigravity] {
        let override_path = prefs.login_path(provider.id());
        let home = match provider {
            Provider::Codex => codex::resolve_home_with_override(override_path.as_deref()),
            Provider::Antigravity => {
                antigravity::resolve_home_with_override(override_path.as_deref())
            }
            _ => None,
        };
        if let Some(home) = home {
            homes.insert(provider, home);
        }
    }
    let host = Arc::new(Host::start_with_login_homes(
        Arc::new(CredentialStore),
        homes,
    ));
    let updates = Arc::new(Updater::default());
    let (app_tx, app_rx) = async_channel::unbounded::<AppEvent>();
    let (watchdog_tx, watchdog_rx) = mpsc::channel::<WatchdogEvent>();
    let state = AppState::new(host, updates, watchdog_tx, app_rx, prefs);

    // GPUI's default DirectComposition presentation sets
    // WS_EX_NOREDIRECTIONBITMAP on created windows; that is incompatible with
    // the WS_EX_LAYERED alpha the flyout uses for its no-flash reveal.
    std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "1");
    shell::diag(&format!(
        "app::run entering GPUI loop (first_run={}, force_open={force_open})",
        state.first_run()
    ));

    gpui_kit::application().with_assets(AppAssets).run({
        let state = Arc::clone(&state);
        move |cx: &mut App| {
            gpui_kit::init(cx);
            let appearance = cx.window_appearance();
            let dark = theme::resolved_is_dark(state.prefs().theme, appearance);
            state.dark.store(dark, Ordering::SeqCst);
            theme::apply_component_theme(cx, dark);
            boot(cx, Arc::clone(&state), app_tx, watchdog_rx, force_open);
        }
    });

    shell::diag("app::run GPUI loop exited; shutting down tray");
    if let Some(tray) = state.tray.get() {
        tray.shutdown(Duration::from_millis(200));
    }
    state.flush_prefs();
    Ok(())
}

fn boot(
    cx: &mut App,
    state: Arc<AppState>,
    app_tx: async_channel::Sender<AppEvent>,
    watchdog_rx: Receiver<WatchdogEvent>,
    force_open: bool,
) {
    // The settings window is created lazily; a closed window must not leave a
    // stale handle behind.
    let state_for_closed = Arc::clone(&state);
    let closed = cx.on_window_closed(move |_cx, window_id| {
        let mut slot = state_for_closed
            .settings_window
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if slot
            .as_ref()
            .is_some_and(|handle| handle.window_id() == window_id)
        {
            *slot = None;
        }
    });
    std::mem::forget(closed);

    let state_for_window = Arc::clone(&state);
    let app_tx_for_window = app_tx.clone();
    let opening = cx.open_window(
        WindowOptions {
            // Keep initial bounds inside the display so `gpui-pre-windows`
            // never substitutes `display.default_bounds()` into
            // `initial_placement` (`show: false` keeps the HWND hidden).
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.0), px(0.0)),
                size(px(WIDTH as f32), px(260.0)),
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(FLYOUT_TITLE.into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        },
        move |window, cx| {
            let hwnd = shell::hwnd_of(window).expect("Windows gives every GPUI window a HWND");
            let tray = TrayRuntime::attach(
                hwnd,
                app_tx_for_window.clone(),
                state_for_window.watchdog_tx.clone(),
                Arc::clone(&state_for_window.updates),
            );
            let _ = state_for_window.tray.set(Arc::clone(&tray));
            let flyout = FlyoutWindow::attach(
                hwnd,
                Arc::clone(&tray),
                app_tx_for_window.clone(),
                state_for_window.watchdog_tx.clone(),
            );
            let _ = state_for_window.flyout.set(Arc::clone(&flyout));
            watchdog::start(flyout, tray, app_tx_for_window, watchdog_rx);
            state_for_window.sync_tooltip();
            cx.new(|cx| FlyoutView::new(state_for_window, window, cx))
        },
    );

    let state_for_open = Arc::clone(&state);
    cx.spawn(async move |cx| match opening.await {
        Ok(_handle) => {
            let first_run = state_for_open.first_run();
            shell::diag(&format!(
                "boot: flyout window created (first_run={first_run}, force_open={force_open})"
            ));
            if force_open || first_run {
                let delay = if force_open {
                    Duration::from_millis(150)
                } else {
                    Duration::from_millis(700)
                };
                let state = Arc::clone(&state_for_open);
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(delay).await;
                    state.open_flyout();
                })
                .detach();
            }
        }
        Err(e) => {
            shell::diag(&format!("boot: cannot create flyout window: {e}"));
            eprintln!("maxtokens: cannot create the flyout window: {e}");
        }
    })
    .detach();

    // Update check, 3 s after the tray is up (best effort, never blocking).
    if update::CHECK_UPDATES {
        let updates = Arc::clone(&state.updates);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(update::STARTUP_DELAY).await;
            update::check_in_background(&updates);
        })
        .detach();
    }
}
