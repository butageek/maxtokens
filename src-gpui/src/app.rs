//! GPUI application boot and the shared state every view reads.
//!
//! There is one `Entity` per window, but no per-window data: both views take an
//! `Arc<AppState>` and render from it. Polling stays in `usage-core`'s
//! `Scheduler` (its own threads); the 250 ms UI tick only notices changes and
//! marks the visible flyout dirty. That keeps the countdown freeze — a hidden
//! flyout is not re-rendered — without an IPC layer, a WebView bridge or a
//! second copy of the readings.
//!
//! Thread story: the tray and the watchdog own their native windows and send
//! [`AppEvent`]s through a `std::sync::mpsc` channel; the views' ticks drain
//! it. Network work (`Host::test_key`, credential-store writes, update checks)
//! runs on GPUI's background executor, never on the frame thread.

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
use usage_core::keystore::{self, CredentialStore, KeyInfo};

use crate::shell;
use crate::shell::flyout::FlyoutWindow;
use crate::shell::tray::{self, TrayHandle};
use crate::shell::watchdog::{self, WatchdogEvent};
use crate::theme;
use crate::views::flyout_window::FlyoutView;

/// Cross-thread wake-ups from the tray and the watchdog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    OpenFlyout,
    OpenSettings,
    CheckUpdates,
    InstallUpdate,
    ReleasesPage,
    Quit,
    FlyoutShown,
    FlyoutHidden,
}

/// Everything below the views. Cheap to clone through `Arc`.
pub struct AppState {
    pub host: Arc<Host>,
    pub updates: Arc<Updater>,
    pub tray: TrayHandle,
    pub watchdog_tx: Sender<WatchdogEvent>,
    prefs: Mutex<Prefs>,
    prefs_revision: AtomicU64,
    keys: Mutex<Vec<KeyInfo>>,
    keys_error: Mutex<Option<String>>,
    keys_revision: AtomicU64,
    events: Mutex<Receiver<AppEvent>>,
    pub flyout: OnceLock<Arc<FlyoutWindow>>,
    pub flyout_visible: AtomicBool,
    pub settings_window: Mutex<Option<AnyWindowHandle>>,
    pub settings_opening: AtomicBool,
    last_tooltip: Mutex<String>,
    dark: AtomicBool,
}

impl AppState {
    fn new(
        host: Arc<Host>,
        updates: Arc<Updater>,
        tray: TrayHandle,
        watchdog_tx: Sender<WatchdogEvent>,
        events: Receiver<AppEvent>,
    ) -> Arc<AppState> {
        let prefs = Prefs::load();
        let (keys, keys_error) = match keystore::infos(host.keys()) {
            Ok(infos) => (infos, None),
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        Arc::new(AppState {
            host,
            updates,
            tray,
            watchdog_tx,
            prefs: Mutex::new(prefs),
            prefs_revision: AtomicU64::new(0),
            keys: Mutex::new(keys),
            keys_error: Mutex::new(keys_error),
            keys_revision: AtomicU64::new(0),
            events: Mutex::new(events),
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

    /// Persists the current in-memory preferences (window geometry changes are
    /// cheap and must not rewrite the file on every frame).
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
        match keystore::infos(self.host.keys()) {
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

    pub fn try_recv_event(&self) -> Option<AppEvent> {
        let receiver = self.events.lock().unwrap_or_else(|e| e.into_inner());
        receiver.try_recv().ok()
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
            .all(|info| !info.from_env && !info.stored)
    }

    /// Reads the scheduler and updates the tray tooltip if the text moved.
    pub fn sync_tooltip(&self) {
        let tip = host::tooltip(&self.host.readings(), self.host.startup_error.as_deref());
        {
            let mut last = self.last_tooltip.lock().unwrap_or_else(|e| e.into_inner());
            if *last == tip {
                return;
            }
            *last = tip.clone();
        }
        self.tray.set_tooltip(tip);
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
        Ok(paths)
    }
}

/// The whole app: tray threads, then the GPUI loop, then the tray icon is
/// removed on the way out.
pub fn run() -> Result<(), String> {
    let host = Arc::new(Host::start(Arc::new(CredentialStore)));
    let updates = Arc::new(Updater::default());
    let (app_tx, app_rx) = mpsc::channel::<AppEvent>();
    let (watchdog_tx, watchdog_rx) = mpsc::channel::<WatchdogEvent>();
    let tray = tray::start(app_tx.clone(), watchdog_tx.clone(), Arc::clone(&updates))?;
    let state = AppState::new(host, updates, Arc::clone(&tray), watchdog_tx, app_rx);

    // GPUI's default DirectComposition presentation sets
    // WS_EX_NOREDIRECTIONBITMAP on created windows; that is incompatible with
    // the WS_EX_LAYERED alpha the flyout uses for its no-flash reveal. The
    // classic DXGI swap chain is the path a layered GPUI window needs, and a
    // tray app has no heavy GPU workload that would miss DirectComposition.
    std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "1");

    gpui_kit::application().with_assets(AppAssets).run({
        let state = Arc::clone(&state);
        move |cx: &mut App| {
            gpui_kit::init(cx);
            let appearance = cx.window_appearance();
            let dark = theme::resolved_is_dark(state.prefs().theme, appearance);
            state.dark.store(dark, Ordering::SeqCst);
            theme::apply_component_theme(cx, dark);
            boot(cx, Arc::clone(&state), app_tx, watchdog_rx);
        }
    });

    tray.shutdown();
    state.flush_prefs();
    Ok(())
}

fn boot(
    cx: &mut App,
    state: Arc<AppState>,
    app_tx: Sender<AppEvent>,
    watchdog_rx: Receiver<WatchdogEvent>,
) {
    // The settings window is created lazily; a closed window must not leave a
    // stale handle behind (the next open would only re-focus air).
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
    let tray_for_window = Arc::clone(&state.tray);
    let app_tx_for_window = app_tx.clone();
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(-10_000.0), px(-10_000.0)),
                size(px(WIDTH as f32), px(320.0)),
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("MaxTokens".into()),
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
            let flyout = FlyoutWindow::attach(hwnd, tray_for_window.clone());
            let _ = state_for_window.flyout.set(Arc::clone(&flyout));
            watchdog::start(
                flyout,
                Arc::clone(&state_for_window.tray),
                app_tx_for_window,
                watchdog_rx,
            );
            cx.new(|cx| FlyoutView::new(state_for_window, window, cx))
        },
    );
    let state_for_open = Arc::clone(&state);
    cx.spawn(async move |cx| {
        match opening.await {
            Ok(_handle) => {
                // First run (no key anywhere): show the empty state once the
                // tray icon has had time to appear.
                if state_for_open.first_run() {
                    let state = Arc::clone(&state_for_open);
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(700))
                            .await;
                        state.open_flyout();
                    })
                    .detach();
                }
            }
            Err(e) => eprintln!("maxtokens: cannot create the flyout window: {e}"),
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

    state.sync_tooltip();
}
