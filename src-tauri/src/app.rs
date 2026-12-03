//! The Tauri shell (Windows first; the code is cross-platform): tray icon +
//! menu, one real window (native title bar, resizable, position and size
//! remembered; closed to the tray), a thread that pushes new readings into
//! the page, the commands the page calls ([`commands`]), and the in-app
//! updater's wiring (checks and installs run off the UI thread; the menu
//! follows [`update::State`]).
//!
//! Rust → UI bridge: whenever the readings move we emit `maxtokens:usage`
//! with a [`Snapshot`]; the page asks for the same on load (`get_usage`) and
//! follows the updater through `maxtokens:update`. `ui/src/ipc.ts` is the
//! typed other end.
//!
//! Later: autostart (`tauri-plugin-autostart`), notifications when a window
//! hits its limit.

use std::sync::{Arc, Mutex};

use tauri::menu::{MenuBuilder, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_window_state::StateFlags;
use usage_core::keystore::CredentialStore;
use usage_core::model::Usage;

use crate::commands::{self, Snapshot};
use crate::host::{menu_lines, Host, UI_TICK};
use crate::update::{self, State, Updater};

const PANEL: &str = "panel";
/// Event: the readings changed (payload: [`Snapshot`]).
pub const USAGE_EVENT: &str = "maxtokens:usage";
/// Event: the updater's state moved (payload: [`update::UpdateView`]).
pub const UPDATE_EVENT: &str = "maxtokens:update";
/// Embedded from `assets/` (see `tools/gen_icon.py`).
const TRAY_ICON: &[u8] = include_bytes!("../../assets/tray.png");

pub struct Shell {
    pub host: Arc<Host>,
    pub updates: Arc<Updater>,
    pub tray: Mutex<Option<tauri::tray::TrayIcon<Rtauri>>>,
    /// The readings last sent to the page (`None` until the first push), so
    /// unchanged readings are not re-sent — but the very first, even empty,
    /// reading is.
    pushed: Mutex<Option<Snapshot>>,
}

type Rtauri = tauri::Wry;

pub fn run() {
    // Keys saved from the settings view live in the OS credential store
    // (Windows Credential Manager); environment variables still win.
    let host = Arc::new(Host::start(Arc::new(CredentialStore)));
    let updates = Arc::new(Updater::default());
    #[cfg_attr(debug_assertions, allow(unused_mut))]
    let mut builder = tauri::Builder::default();
    // Release builds only (the installed app): a second launch reaches the
    // running instance — Start menu → show the window, `--quit` → quit, which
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
        // The window is a real window: where the user left it, as big as they
        // made it. Visibility is not restored — the window opens on every
        // launch (tauri.conf.json), and closing it only hides it to the tray.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::get_usage,
            commands::refresh,
            commands::get_keys,
            commands::set_key,
            commands::remove_key,
            commands::test_key,
            commands::open_releases_page,
            commands::check_for_updates,
            commands::get_update_state,
            commands::install_update,
        ])
        .manage(Shell {
            host,
            updates,
            tray: Mutex::new(None),
            pushed: Mutex::new(None),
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
                    "toggle" => show_panel(app),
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
                        if let Err(e) = commands::open_releases(app) {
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

            // The window (tauri.conf.json: centered the first time, the
            // window-state plugin restores it afterwards) opens on launch and
            // asks for the readings itself; the loop below keeps them fresh.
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
            // The close button hides the window to the tray: the app keeps
            // running (the tray icon and its menu stay), and Quit — only from
            // the tray menu — is what ends it. See the window's one-line note
            // in AGENTS.md "Window rules".
            WindowEvent::CloseRequested { api, .. } if window.label() == PANEL => {
                api.prevent_close();
                let _ = window.hide();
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

/// Brings the window up and to the front, however it was left (hidden behind
/// the tray, minimized, behind another window). Never hides it.
fn show_panel(app: &AppHandle<Rtauri>) {
    if let Some(panel) = app.get_webview_window(PANEL) {
        let _ = panel.unminimize();
        let _ = panel.show();
        let _ = panel.set_focus();
        // The page may have (re)loaded while hidden: always push on show.
        push_readings(app, true);
    }
}

/// Tray left-click: hide the window when it is the one in front, otherwise
/// show it (a click should never make a window that is behind others vanish).
fn toggle_panel(app: &AppHandle<Rtauri>) {
    if let Some(panel) = app.get_webview_window(PANEL) {
        if panel.is_visible().unwrap_or(false) && panel.is_focused().unwrap_or(true) {
            let _ = panel.hide();
        } else {
            show_panel(app);
        }
    }
}

/// A second launch of a release build (single-instance plugin): the new
/// process hands its arguments to us and exits. `--quit` is the installer's
/// and uninstaller's clean stop — the tray's own Quit, icon removed; anything
/// else (Start menu, a second click on the exe) brings the window up.
#[cfg(not(debug_assertions))]
fn second_launch(app: &AppHandle<Rtauri>, args: &[String]) {
    if args.iter().any(|arg| arg == "--quit") {
        app.exit(0);
    } else {
        show_panel(app);
    }
}

fn refresh(app: &AppHandle<Rtauri>) {
    let shell = app.state::<Shell>();
    shell.host.refresh();
    push_readings(app, true);
}

/// Watches the scheduler and the updater; sends changed readings to the page
/// and rebuilds the tray menu when either moved.
fn ui_loop(app: AppHandle<Rtauri>, host: Arc<Host>, updates: Arc<Updater>) {
    // `None` forces one rebuild: the startup check may land while we run,
    // and with no provider keys the readings never change.
    let mut revision = None;
    loop {
        let changed = push_readings(&app, false);
        let current = updates.revision();
        let moved = revision != Some(current);
        if moved {
            revision = Some(current);
            let _ = app.emit(UPDATE_EVENT, update::view(&updates.state()));
        }
        if changed || moved {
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
pub(crate) fn push_readings(app: &AppHandle<Rtauri>, force: bool) -> bool {
    let shell = app.state::<Shell>();
    let snapshot = commands::snapshot(&shell.host);
    {
        let mut pushed = shell.pushed.lock().unwrap();
        if !force && pushed.as_ref() == Some(&snapshot) {
            return false;
        }
        *pushed = Some(snapshot.clone());
    }
    if let Err(e) = app.emit(USAGE_EVENT, snapshot) {
        eprintln!("maxtokens: sending the readings to the window failed: {e}");
    }
    true
}
