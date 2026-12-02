//! The Tauri shell (Windows first; the code is cross-platform): tray icon +
//! menu, a hidden panel window that toggles from the tray, a thread that
//! pushes new readings into the page, and the in-app updater's wiring
//! (checks and installs run off the UI thread; the menu follows
//! [`update::State`]).
//!
//! Rust → UI bridge: the page exposes `window.__MAXTOKENS__` (a `Usage[]`);
//! after every change we assign it and dispatch `maxtokens:usage` on
//! `window`. The UI falls back to demo data when nothing was injected, so it
//! also runs under plain `vite dev`. No `@tauri-apps/api` needed.
//!
//! Later: autostart (`tauri-plugin-autostart`), positioning the panel next to
//! the tray icon (`TrayIcon::rect`), notifications when a window hits its limit.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::menu::{MenuBuilder, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_opener::OpenerExt;
use usage_core::model::Usage;

use crate::host::{menu_lines, Host, UI_TICK};
use crate::update::{self, State, Updater};

const PANEL: &str = "panel";
/// Embedded from `assets/` (see `tools/gen_icon.py`).
const TRAY_ICON: &[u8] = include_bytes!("../../assets/tray.png");
const FIRST_ROUND_TIMEOUT: Duration = Duration::from_secs(25);

struct Shell {
    host: Arc<Host>,
    updates: Arc<Updater>,
    tray: Mutex<Option<tauri::tray::TrayIcon<Rtauri>>>,
    /// The readings last pushed to the page (`None` until the first push), so
    /// unchanged readings are not re-sent — but the very first, even empty,
    /// reading is (it must replace the page's demo data).
    pushed: Mutex<Option<Vec<Usage>>>,
    /// When the panel was last hidden by losing focus: a tray click that
    /// arrives right after that (the click itself stole the focus) must not
    /// re-open it.
    hidden_at: Mutex<Option<Instant>>,
}

/// Tray clicks within this window after a blur-hide are treated as "close".
const BLUR_GRACE: Duration = Duration::from_millis(350);

type Rtauri = tauri::Wry;

pub fn run() {
    let host = Arc::new(Host::start());
    let updates = Arc::new(Updater::default());
    #[cfg_attr(debug_assertions, allow(unused_mut))]
    let mut builder = tauri::Builder::default();
    // Release builds only (the installed app): a second launch reaches the
    // running instance — Start menu → show the panel, `--quit` → quit, which
    // is how tools/install.ps1 closes MaxTokens cleanly. Debug builds skip it
    // so a running installed MaxTokens never swallows `npm run app:dev`.
    #[cfg(not(debug_assertions))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            second_launch(app, &args);
        }));
    }
    builder
        .plugin(tauri_plugin_opener::init())
        .manage(Shell {
            host,
            updates,
            tray: Mutex::new(None),
            pushed: Mutex::new(None),
            hidden_at: Mutex::new(None),
        })
        .setup(|app| {
            let shell = app.state::<Shell>();
            let host = Arc::clone(&shell.host);
            let updates = Arc::clone(&shell.updates);

            let icon = tauri::image::Image::from_bytes(TRAY_ICON)?;
            let menu = build_menu(
                app.handle(),
                &host.readings(),
                host.startup_error.as_deref(),
                &updates.state(),
            )?;
            let tray = TrayIconBuilder::with_id("main")
                .icon(icon)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip(host_tooltip(&host))
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "toggle" => toggle_panel(app),
                    "refresh" => refresh(app),
                    "check-updates" => {
                        update::check_in_background(&app.state::<Shell>().updates);
                    }
                    "install-update" => {
                        let updates = Arc::clone(&app.state::<Shell>().updates);
                        if let Err(e) = update::install_in_background(&updates) {
                            eprintln!("maxtokens: cannot install the update: {e}");
                        }
                    }
                    "releases-page" => {
                        if let Err(e) = app.opener().open_url(update::RELEASES_URL, None::<&str>) {
                            eprintln!("maxtokens: cannot open the releases page: {e}");
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_panel(tray.app_handle());
                    }
                })
                .build(app)?;
            *app.state::<Shell>().tray.lock().unwrap() = Some(tray);

            // The panel is created hidden by tauri.conf.json; place it and prime
            // it with whatever we have once the page is up.
            if let Some(panel) = app.get_webview_window(PANEL) {
                let _ = panel.center();
            }

            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("maxtokens-ui".into())
                .spawn(move || ui_loop(handle, host, updates))?;

            if update::CHECK_UPDATES {
                let updates = Arc::clone(&app.state::<Shell>().updates);
                std::thread::Builder::new()
                    .name("maxtokens-update-startup".into())
                    .spawn(move || {
                        std::thread::sleep(update::STARTUP_DELAY);
                        update::check_in_background(&updates);
                    })?;
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == PANEL => {
                // Closing the panel hides it; the app lives in the tray.
                api.prevent_close();
                let _ = window.hide();
            }
            // Popover behaviour: clicking elsewhere closes the panel.
            WindowEvent::Focused(false)
                if window.label() == PANEL && window.is_visible().unwrap_or(false) =>
            {
                let _ = window.hide();
                if let Some(shell) = window.app_handle().try_state::<Shell>() {
                    *shell.hidden_at.lock().unwrap() = Some(Instant::now());
                }
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("error while building the MaxTokens app")
        .run(|_, _| {});
}

fn host_tooltip(host: &Host) -> String {
    let startup_error = host.startup_error.clone();
    crate::host::tooltip(&host.readings(), startup_error.as_deref())
}

fn build_menu(
    app: &AppHandle<Rtauri>,
    readings: &[Usage],
    startup_error: Option<&str>,
    update: &State,
) -> tauri::Result<tauri::menu::Menu<Rtauri>> {
    let mut menu = MenuBuilder::new(app);
    for (index, line) in menu_lines(readings, startup_error, update)
        .into_iter()
        .enumerate()
    {
        if line.text == "─" {
            menu = menu.separator();
        } else if line.id.is_empty() {
            // Informational rows: disabled text items (they need a unique id).
            menu = menu.item(&MenuItem::with_id(
                app,
                format!("info-{index}"),
                &line.text,
                false,
                None::<&str>,
            )?);
        } else {
            menu = menu.item(&MenuItem::with_id(
                app,
                line.id,
                &line.text,
                line.enabled,
                None::<&str>,
            )?);
        }
    }
    menu.build()
}

fn toggle_panel(app: &AppHandle<Rtauri>) {
    if let Some(panel) = app.get_webview_window(PANEL) {
        let just_hid = app
            .try_state::<Shell>()
            .and_then(|shell| *shell.hidden_at.lock().unwrap())
            .is_some_and(|t| t.elapsed() < BLUR_GRACE);
        if just_hid || (panel.is_visible().unwrap_or(false) && panel.is_focused().unwrap_or(true)) {
            let _ = panel.hide();
        } else {
            let _ = panel.center();
            let _ = panel.show();
            let _ = panel.set_focus();
            // The page may have (re)loaded while hidden: always push on show.
            push_readings(app, true);
        }
    }
}

/// A second launch of a release build (single-instance plugin): the new
/// process hands its arguments to us and exits. `--quit` is the installer's
/// and uninstaller's clean stop — the tray's own Quit, icon removed; anything
/// else (Start menu, a second click on the exe) shows the panel.
#[cfg(not(debug_assertions))]
fn second_launch(app: &AppHandle<Rtauri>, args: &[String]) {
    if args.iter().any(|arg| arg == "--quit") {
        app.exit(0);
    } else {
        toggle_panel(app);
    }
}

fn refresh(app: &AppHandle<Rtauri>) {
    let shell = app.state::<Shell>();
    shell.host.refresh();
    push_readings(app, true);
}

/// Watches the scheduler and the updater; pushes changed readings to the page
/// and rebuilds the tray menu when either moved.
fn ui_loop(app: AppHandle<Rtauri>, host: Arc<Host>, updates: Arc<Updater>) {
    // Wait (briefly) for the first round so the first paint has real data.
    host.wait_first_round(FIRST_ROUND_TIMEOUT);
    // `None` forces one rebuild: the startup check may have landed while we
    // waited, and with no provider keys the readings never change again.
    let mut menu_revision = None;
    loop {
        let changed = push_readings(&app, false);
        let revision = updates.revision();
        if changed || menu_revision != Some(revision) {
            menu_revision = Some(revision);
            rebuild_menu(&app, &host, &updates);
        }
        std::thread::sleep(UI_TICK);
    }
}

fn rebuild_menu(app: &AppHandle<Rtauri>, host: &Host, updates: &Updater) {
    let shell = app.state::<Shell>();
    let tray = shell.tray.lock().unwrap();
    let Some(tray) = tray.as_ref() else {
        return;
    };
    let _ = tray.set_tooltip(Some(host_tooltip(host)));
    match build_menu(
        app,
        &host.readings(),
        host.startup_error.as_deref(),
        &updates.state(),
    ) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(e) => eprintln!("maxtokens: rebuilding the tray menu failed: {e}"),
    }
}

/// Sends the readings to the page unless they match the last push (or
/// `force`). Returns whether anything was sent.
fn push_readings(app: &AppHandle<Rtauri>, force: bool) -> bool {
    let shell = app.state::<Shell>();
    let readings = shell.host.readings();
    {
        let mut pushed = shell.pushed.lock().unwrap();
        if !force && pushed.as_ref() == Some(&readings) {
            return false;
        }
        *pushed = Some(readings.clone());
    }
    if let Some(panel) = app.get_webview_window(PANEL) {
        match serde_json::to_string(&readings) {
            Ok(json) => {
                let script = format!(
                    "window.__MAXTOKENS__ = {json}; window.dispatchEvent(new Event('maxtokens:usage'));"
                );
                let _ = panel.eval(&script);
            }
            Err(e) => eprintln!("maxtokens: serializing readings failed: {e}"),
        }
    }
    true
}
