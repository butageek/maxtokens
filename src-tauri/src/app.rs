//! The Tauri shell (Windows first; the code is cross-platform): tray icon +
//! minimal menu, the flyout that hangs over the icon ([`flyout`] holds the
//! rules and the maths, this file performs them), the close watchdog that
//! polls the cursor while the flyout is shown, the settings window (an
//! ordinary, decorated window created on first use), a thread that pushes
//! new readings into the pages, the commands the pages call ([`commands`]),
//! and the in-app updater's wiring (checks and installs run off the UI
//! thread; the menu follows [`update::State`]).
//!
//! Rust → UI bridge: whenever the readings move we emit `maxtokens:usage`
//! with a [`Snapshot`]; the page asks for the same on load (`get_usage`) and
//! follows the updater through `maxtokens:update`. `ui/src/ipc.ts` is the
//! typed other end. The page tells the shell two things about itself:
//! whether a text field has focus (`panel_editing`) and how tall its
//! content laid out (`set_panel_height`); and it hands Esc over
//! (`close_panel`). Where the pointer is, is the shell's own business — the
//! watchdog reads the cursor, not the page.
//!
//! Later: autostart (`tauri-plugin-autostart`), notifications when a window
//! hits its limit.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, Theme, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_window_state::StateFlags;
use usage_core::keystore::CredentialStore;

use crate::commands::{self, Snapshot};
use crate::flyout::{self, Action, Flyout, Gate, Rect, Step};
use crate::host::{menu_lines, Host, UI_TICK};
use crate::update::{self, State, Updater};

const PANEL: &str = "panel";
/// The tray icon's id (`app.tray_by_id(TRAY_ID)` — no separate mutex around it,
/// which previously caused an AB-BA deadlock between `ui_loop` and the main thread).
const TRAY_ID: &str = "main";
/// The settings window ([`open_settings`]); its entry in `tauri.conf.json`
/// has `create: false` — it is built the first time it is asked for.
const SETTINGS: &str = "settings";
/// Event: the readings changed (payload: [`Snapshot`]).
pub const USAGE_EVENT: &str = "maxtokens:usage";
/// Event: the updater's state moved (payload: [`update::UpdateView`]).
pub const UPDATE_EVENT: &str = "maxtokens:update";
/// Event sent to the flyout panel when it is shown or hidden (payload: `bool`),
/// so the page pauses its countdown timer while hidden.
pub const PANEL_VISIBLE_EVENT: &str = "maxtokens:panel-visible";
/// Embedded from `assets/` (see `tools/gen_icon.py`).
const TRAY_ICON: &[u8] = include_bytes!("../../assets/tray.png");
/// The panel's height until the page has laid out and said how tall it is.
const FIRST_HEIGHT: f64 = 320.0;
/// First run (no key anywhere): open the flyout this long after the tray is
/// up — its rect is not known the moment the icon appears.
const FIRST_RUN_DELAY: Duration = Duration::from_millis(700);
/// Safety net for the hidden settings window: if WebView2 delays or skips the
/// page's `settings_ready` handshake, reveal the window anyway after this long.
const SETTINGS_SHOW_FALLBACK: Duration = Duration::from_millis(1000);

pub struct Shell {
    pub host: Arc<Host>,
    pub updates: Arc<Updater>,
    /// The flyout's state machine (`flyout.rs`); moved on the main thread
    /// only (event handlers, commands, timer callbacks).
    pub flyout: Mutex<Flyout>,
    /// The content height the page asked for, logical px ([`commands::set_panel_height`]).
    pub height: Mutex<f64>,
    /// The close watchdog's switch: `perform` turns it with the window.
    pub gate: Arc<Gate>,
    /// True while a background task is building the settings window, so rapid
    /// clicks do not race to create two `"settings"` windows.
    settings_opening: AtomicBool,
    /// User's chosen window theme (`None` = follow the OS). Applied to the
    /// settings window's native title bar as well as newly built windows.
    theme: Mutex<Option<Theme>>,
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
    // running instance — Start menu → open the flyout, `--quit` → quit, which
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
        // The settings window remembers its position, size and maximized
        // state. The flyout is denylisted (the shell places it over the tray
        // icon every time), and VISIBLE is left out so a window built hidden
        // stays so until its page has painted (`settings_ready`).
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&[PANEL])
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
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
            commands::open_settings,
            commands::settings_ready,
            commands::set_theme,
            commands::panel_editing,
            commands::panel_blur,
            commands::set_panel_height,
            commands::close_panel,
        ])
        .manage(Shell {
            host,
            updates,
            flyout: Mutex::new(Flyout::default()),
            height: Mutex::new(FIRST_HEIGHT),
            gate: Arc::new(Gate::new()),
            settings_opening: AtomicBool::new(false),
            theme: Mutex::new(None),
            pushed: Mutex::new(None),
        })
        .setup(|app| {
            let shell = app.state::<Shell>();
            let host = Arc::clone(&shell.host);
            let updates = Arc::clone(&shell.updates);

            let icon = tauri::image::Image::from_bytes(TRAY_ICON)?;
            let menu = build_menu(app.handle(), &updates.state())?;
            let _tray = TrayIconBuilder::with_id(TRAY_ID)
                .icon(icon)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip(host_tooltip(&host))
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => with_flyout(app, Flyout::open),
                    "settings" => {
                        // Never build a WebView2 window synchronously inside a
                        // main-thread menu callback on Windows — that deadlocks.
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(e) = open_settings(handle).await {
                                eprintln!("maxtokens: cannot open the settings window: {e}");
                            }
                        });
                    }
                    "check-updates" => {
                        update::check_in_background(&app.state::<Shell>().updates);
                    }
                    "install-update" => {
                        let updates = Arc::clone(&app.state::<Shell>().updates);
                        tauri::async_runtime::spawn_blocking(move || {
                            if let Err(e) = update::install_in_background(&updates) {
                                eprintln!("maxtokens: cannot install the update: {e}");
                            }
                        });
                    }
                    "releases-page" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            if let Err(e) = commands::open_releases(&handle) {
                                eprintln!("maxtokens: cannot open the releases page: {e}");
                            }
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    let app = tray.app_handle();
                    match event {
                        TrayIconEvent::Enter { .. } => with_flyout(app, Flyout::tray_enter),
                        TrayIconEvent::Leave { .. } => with_flyout(app, Flyout::tray_leave),
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } => with_flyout(app, Flyout::tray_click),
                        // Right-clicking opens the native tray context menu:
                        // dismiss the flyout so it never lingers behind/over it.
                        TrayIconEvent::Click {
                            button: MouseButton::Right,
                            ..
                        } => with_flyout(app, Flyout::dismiss),
                        _ => {}
                    }
                })
                .build(app)?;

            // The close watchdog: one thread for the life of the app,
            // parked until the flyout is first shown.
            start_watchdog(app.handle(), Arc::clone(&app.state::<Shell>().gate))?;

            // The panel (tauri.conf.json: hidden, no decorations, on top,
            // never in the taskbar) is placed and shown by `show_panel`;
            // it asks for the readings itself and the loop below keeps them fresh.
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("maxtokens-ui".into())
                .spawn(move || ui_loop(handle, updates))?;

            // First run — no key in the environment or the store: bring the
            // flyout up once so **Add API key** is one click away, as the
            // window used to be on every launch.
            if app.state::<Shell>().host.readings().is_empty() {
                let handle = app.handle().clone();
                std::thread::Builder::new()
                    .name("maxtokens-first-run".into())
                    .spawn(move || {
                        std::thread::sleep(FIRST_RUN_DELAY);
                        let handle2 = handle.clone();
                        let _ =
                            handle.run_on_main_thread(move || with_flyout(&handle2, Flyout::open));
                    })?;
            }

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
        .on_window_event(|window, event| {
            if window.label() != PANEL {
                return;
            }
            let app = window.app_handle();
            match event {
                // No close button (decorations: false), but Alt+F4 while the
                // flyout has focus lands here: hide it to the tray, the app
                // keeps running (Quit is only in the tray menu).
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    with_flyout(app, Flyout::dismiss);
                }
                // The user clicked inside (a hover-open takes no focus):
                // from now on the flyout stays until dismissed.
                WindowEvent::Focused(true) => with_flyout(app, Flyout::focus_gained),
                // A click outside, Alt-Tab: close — unless the window still
                // holds the foreground (Win32 focus moved to the WebView2
                // child when clicking inside) or the cursor is on the tray
                // icon (the icon's own click is about to toggle).
                WindowEvent::Focused(false) => {
                    if let Some(panel) = app.get_webview_window(PANEL) {
                        if foreground(&panel) == Some(true) {
                            return;
                        }
                    }
                    with_flyout(app, |f| f.focus_lost(cursor_on_icon(app)));
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building the MaxTokens app")
        .run(|_, _| {});
}

fn host_tooltip(host: &Host) -> String {
    let startup_error = host.startup_error.clone();
    crate::host::tooltip(&host.readings(), startup_error.as_deref())
}

fn build_menu(app: &AppHandle<Rtauri>, update: &State) -> tauri::Result<tauri::menu::Menu<Rtauri>> {
    use tauri::menu::{MenuBuilder, MenuItem};
    let mut menu = MenuBuilder::new(app);
    for (index, line) in menu_lines(update).into_iter().enumerate() {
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

// -------------------------------------------------------------- flyout ----

/// Moves the flyout's state machine with `f` and does what the resulting
/// [`Step`] says: show (with or without focus), hide, arm a timer. Showing
/// and hiding also turn the watchdog's gate (`start_watchdog`).
fn with_flyout(app: &AppHandle<Rtauri>, f: impl FnOnce(&mut Flyout) -> Step) {
    let step = {
        let shell = app.state::<Shell>();
        let mut flyout = shell.flyout.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut flyout)
    };
    perform(app, step);
}

fn perform(app: &AppHandle<Rtauri>, step: Step) {
    match step.action {
        Action::Show { focus } => {
            show_panel(app, focus);
            app.state::<Shell>().gate.set(true);
            let _ = app.emit_to(PANEL, PANEL_VISIBLE_EVENT, true);
        }
        Action::Hide => {
            app.state::<Shell>().gate.set(false);
            let _ = app.emit_to(PANEL, PANEL_VISIBLE_EVENT, false);
            if let Some(panel) = app.get_webview_window(PANEL) {
                let _ = panel.hide();
            }
        }
        Action::Nothing => {}
    }
    if let Some(armed) = step.timer {
        arm(app, armed);
    }
}

/// Fires an armed timer on the main thread after its delay; the state
/// machine ignores a timer whose ticket is no longer the one armed. The wait
/// runs on Tauri's blocking pool (its threads are reused), not the UI thread.
fn arm(app: &AppHandle<Rtauri>, armed: flyout::Armed) {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(armed.after);
        let handle2 = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let on_icon = cursor_on_icon(&handle2);
            with_flyout(&handle2, |f| f.fired(armed.ticket, on_icon))
        });
    });
}

// ---------------------------------------------------------- the watchdog ---

/// The close watchdog: one thread for the life of the app, parked in the
/// gate while the flyout is hidden and polling it every [`flyout::POLL`]
/// while it is shown. The poll itself ([`watchdog_tick`]) runs on the main
/// thread, where the state machine lives; `run_on_main_thread` failing
/// means the app is on its way out, and the thread ends with it.
fn start_watchdog(app: &AppHandle<Rtauri>, gate: Arc<Gate>) -> std::io::Result<()> {
    let handle = app.clone();
    std::thread::Builder::new()
        .name("maxtokens-watchdog".into())
        .spawn(move || loop {
            gate.wait_shown();
            std::thread::sleep(flyout::POLL);
            if !gate.is_shown() {
                continue;
            }
            let tick = handle.clone();
            if handle
                .run_on_main_thread(move || watchdog_tick(&tick))
                .is_err()
            {
                break;
            }
        })?;
    Ok(())
}

/// One poll: the cursor against the panel's outer rect (frame included)
/// and the tray icon's, and whether the window has the foreground, into
/// [`Flyout::poll`] — which closes a flyout that lost focus or an unfocused
/// flyout the cursor has left.
fn watchdog_tick(app: &AppHandle<Rtauri>) {
    let Some(panel) = app.get_webview_window(PANEL) else {
        return;
    };
    let (Ok(cursor), Ok(position), Ok(size), Some(focused)) = (
        app.cursor_position(),
        panel.outer_position(),
        panel.outer_size(),
        foreground(&panel),
    ) else {
        return;
    };
    let outer = Rect {
        x: position.x,
        y: position.y,
        w: size.width as i32,
        h: size.height as i32,
    };
    let on_panel = outer.contains(cursor.x, cursor.y);
    let seen_foreground = app
        .state::<Shell>()
        .flyout
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .has_seen_foreground();
    // `icon_rect` calls Shell_NotifyIconGetRect (an RPC to explorer.exe).
    // Skip it while the flyout has foreground or the cursor is on an unfocused
    // panel; query it only when the cursor left the panel or focus just dropped.
    let icon = if !focused && (!on_panel || seen_foreground) {
        icon_rect(app)
    } else {
        None
    };
    with_flyout(app, |f| {
        f.poll((cursor.x, cursor.y), outer, icon, focused, Instant::now())
    });
}

/// Whether `panel` is the foreground window — the one the user is working
/// in. Not tao's `is_focused()`: that is the top-level HWND's own Win32
/// focus, which is gone the moment the WebView2 child takes it (every click
/// into the page) while the window is very much in use. `None` without a
/// handle (the window is going away), and the poll is skipped.
#[cfg(windows)]
fn foreground(panel: &tauri::WebviewWindow<Rtauri>) -> Option<bool> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let hwnd = panel.hwnd().ok()?;
    // SAFETY: `GetForegroundWindow` has no preconditions.
    Some(unsafe { GetForegroundWindow() } == hwnd)
}

#[cfg(not(windows))]
fn foreground(panel: &tauri::WebviewWindow<Rtauri>) -> Option<bool> {
    panel.is_focused().ok()
}

/// Brings the flyout up over the tray icon. `focus` only for a click: a
/// hover-open shows the window while it cannot be activated — otherwise
/// `show()` (SW_SHOW) would pull the foreground away from the application
/// the user is working in — and makes it focusable again right after, so
/// clicking inside focuses it as any window.
fn show_panel(app: &AppHandle<Rtauri>, focus: bool) {
    let Some(panel) = app.get_webview_window(PANEL) else {
        return;
    };
    layout(app, &panel);
    if focus {
        let _ = panel.show();
        let _ = panel.set_focus();
    } else {
        let _ = panel.set_focusable(false);
        let _ = panel.show();
        let _ = panel.set_focusable(true);
    }
    // The page may have (re)loaded while hidden: always push on show.
    push_readings(app, true);
}

/// Sizes the panel to the height the page asked for (within the work area)
/// and places its client area over the tray icon, on the monitor holding
/// it: `flyout::place`.
///
/// Order matters on a multi-monitor box with mixed scale factors: the move
/// comes first, since crossing to a monitor with another DPI makes Windows
/// resize the window (`WM_DPICHANGED`; tao keeps its *logical* size) — and
/// the size is set after that, in physical px for the monitor's scale, so it
/// is right whether the DPI change lands on the move or only when the window
/// is shown. The hidden frame around the client area scales with the DPI too,
/// so it is measured where the window is now and the final position is
/// computed with it.
fn layout(app: &AppHandle<Rtauri>, panel: &tauri::WebviewWindow<Rtauri>) {
    let shell = app.state::<Shell>();
    let requested = *shell.height.lock().unwrap_or_else(|e| e.into_inner());
    let icon = icon_rect(app);
    let monitor = monitor_of_icon(app, icon);
    let scale = monitor
        .as_ref()
        .map(Monitor::scale_factor)
        .or_else(|| panel.scale_factor().ok())
        .unwrap_or(1.0);
    let work = work_area(monitor.as_ref());
    let client = flyout::physical(
        (flyout::WIDTH, flyout::fit_height(requested, work.h, scale)),
        scale,
    );
    let gap = (f64::from(flyout::GAP) * scale).round() as i32;

    let at = |frame: flyout::Frame| {
        let (x, y) = flyout::place(icon, work, client, frame, gap);
        PhysicalPosition::new(x, y)
    };
    let first = at(frame_of(panel));
    if panel.outer_position().ok() != Some(first) {
        let _ = panel.set_position(first);
    }
    set_client_size(panel, client);
    let final_pos = at(frame_of(panel));
    if panel.outer_position().ok() != Some(final_pos) {
        let _ = panel.set_position(final_pos);
    }
}

/// Makes the panel's client area exactly `size` (physical px). `set_size`
/// is the client size, the hidden frame being the window library's to add —
/// but a frame or a DPI rounding it does not account for would leave the
/// page short of what it measured, and a scrollbar for a fraction of a
/// pixel. So the client area is read back once and any difference asked
/// for; a second ask is never needed, the window sizes linearly.
fn set_client_size(panel: &tauri::WebviewWindow<Rtauri>, size: (i32, i32)) {
    if let Ok(inner) = panel.inner_size() {
        if inner.width as i32 == size.0 && inner.height as i32 == size.1 {
            return;
        }
    }
    let ask = |(w, h): (i32, i32)| {
        let _ = panel.set_size(PhysicalSize::new(w.max(1) as u32, h.max(1) as u32));
    };
    ask(size);
    if let Ok(inner) = panel.inner_size() {
        let missing = (size.0 - inner.width as i32, size.1 - inner.height as i32);
        if missing != (0, 0) {
            ask((size.0 + missing.0, size.1 + missing.1));
        }
    }
}

/// The hidden frame Windows keeps around an undecorated window with a
/// shadow: the client area sits this far into the outer rect
/// (`inner − outer`), and it scales with the window's DPI.
fn frame_of(panel: &tauri::WebviewWindow<Rtauri>) -> flyout::Frame {
    match (panel.inner_position(), panel.outer_position()) {
        (Ok(inner), Ok(outer)) => flyout::Frame {
            left: inner.x - outer.x,
            top: inner.y - outer.y,
        },
        _ => flyout::Frame::default(),
    }
}

/// The tray icon's rect, when Explorer will say (it is hidden in the
/// overflow area, or restarting, otherwise). Physical pixels; a logical rect
/// (not what the tray reports) is taken at face value.
fn icon_rect(app: &AppHandle<Rtauri>) -> Option<Rect> {
    let tray = app.tray_by_id(TRAY_ID)?;
    let rect = tray.rect().ok()??;
    // `to_physical` is the identity on a physical rect and scales a logical one.
    let position: PhysicalPosition<i32> = rect.position.to_physical(1.0);
    let size: PhysicalSize<u32> = rect.size.to_physical(1.0);
    (size.width > 0 && size.height > 0).then_some(Rect {
        x: position.x,
        y: position.y,
        w: size.width as i32,
        h: size.height as i32,
    })
}

/// The monitor holding the tray icon (its centre), else the primary one.
fn monitor_of_icon(app: &AppHandle<Rtauri>, icon: Option<Rect>) -> Option<Monitor> {
    let point = icon.map(|r| (f64::from(r.center_x()), f64::from(r.center_y())));
    point
        .and_then(|(x, y)| app.monitor_from_point(x, y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
}

/// The work area (screen minus taskbar) of `monitor`; a 1080p guess without.
fn work_area(monitor: Option<&Monitor>) -> Rect {
    monitor
        .map(|m| {
            let area = m.work_area();
            Rect {
                x: area.position.x,
                y: area.position.y,
                w: area.size.width as i32,
                h: area.size.height as i32,
            }
        })
        .unwrap_or(Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        })
}

/// Whether the cursor is on the tray icon right now.
fn cursor_on_icon(app: &AppHandle<Rtauri>) -> bool {
    match (icon_rect(app), app.cursor_position()) {
        (Some(rect), Ok(cursor)) => rect.contains(cursor.x, cursor.y),
        _ => false,
    }
}

/// A second launch of a release build (single-instance plugin): the new
/// process hands its arguments to us and exits. `--quit` is the installer's
/// and uninstaller's clean stop — the tray's own Quit, icon removed; anything
/// else (Start menu, a second click on the exe) opens the flyout.
#[cfg(not(debug_assertions))]
fn second_launch(app: &AppHandle<Rtauri>, args: &[String]) {
    if args.iter().any(|arg| arg == "--quit") {
        app.exit(0);
    } else {
        with_flyout(app, Flyout::open);
    }
}

/// The page's `panel_editing`: a text field has focus.
pub(crate) fn panel_editing(app: &AppHandle<Rtauri>, editing: bool) {
    with_flyout(app, |f| f.editing(editing));
}

/// The page's `window.blur`: on Windows, WebView2's child HWND owns keyboard
/// focus, so tao can miss `WindowEvent::Focused(false)` when the user clicks
/// another app or Alt-Tabs. Verify against the real foreground window and
/// close immediately unless the click was on the tray icon itself.
pub(crate) fn panel_blur(app: &AppHandle<Rtauri>) {
    let Some(panel) = app.get_webview_window(PANEL) else {
        return;
    };
    if foreground(&panel) != Some(true) {
        with_flyout(app, |f| f.focus_lost(cursor_on_icon(app)));
    }
}

/// The page's `set_panel_height`: how tall its content is (logical px).
/// Applied the next time the flyout is placed — or now, while it is up —
/// skipping no-op updates so steady-state renders never thrash Win32 layout.
pub(crate) fn set_panel_height(app: &AppHandle<Rtauri>, height: f64) {
    let height = height.max(0.0);
    let shell = app.state::<Shell>();
    let changed = {
        let mut current = shell.height.lock().unwrap_or_else(|e| e.into_inner());
        let changed = (*current - height).abs() > 0.01;
        *current = height;
        changed
    };
    if !changed {
        return;
    }
    if !shell
        .flyout
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_visible()
    {
        return;
    }
    if let Some(panel) = app.get_webview_window(PANEL) {
        layout(app, &panel);
    }
}

/// The page's `close_panel` (Esc).
pub(crate) fn close_panel(app: &AppHandle<Rtauri>) {
    with_flyout(app, Flyout::dismiss);
}

// ------------------------------------------------------- settings window ----

/// Clears `Shell::settings_opening` when dropped so a failure or early return
/// can never wedge future attempts to open the settings window.
struct OpeningGuard(AppHandle<Rtauri>);

impl Drop for OpeningGuard {
    fn drop(&mut self) {
        self.0
            .state::<Shell>()
            .settings_opening
            .store(false, Ordering::Release);
    }
}

/// Brings the settings window up: created from its `tauri.conf.json` entry
/// the first time (hidden — the window-state plugin restores where it was
/// and how big), or shown and focused when it already exists. Closing it
/// destroys it, so the next call builds it again; only one exists at a time.
///
/// Async on purpose: on Windows, calling `WebviewWindowBuilder::build()`
/// synchronously inside a main-thread command or tray menu event deadlocks
/// WebView2 / tao's event loop.
pub(crate) async fn open_settings(app: AppHandle<Rtauri>) -> Result<(), String> {
    let dismiss_handle = app.clone();
    let _ = app.run_on_main_thread(move || with_flyout(&dismiss_handle, Flyout::dismiss));

    if let Some(window) = app.get_webview_window(SETTINGS) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    let shell = app.state::<Shell>();
    if shell
        .settings_opening
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(());
    }
    let _guard = OpeningGuard(app.clone());

    if let Some(window) = app.get_webview_window(SETTINGS) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == SETTINGS)
        .cloned()
        .ok_or_else(|| format!("the `{SETTINGS}` window is not in tauri.conf.json"))?;

    let theme = *app
        .state::<Shell>()
        .theme
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let app_build = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        WebviewWindowBuilder::from_config(&app_build, &config)
            .and_then(|builder| builder.theme(theme).build())
    })
    .await
    .map_err(|e| format!("cannot create the settings window: {e}"))?
    .map_err(|e| format!("cannot create the settings window: {e}"))?;

    // Safety net: the settings page calls `settings_ready` after first paint
    // to avoid a white flash in dark mode. If WebView2 ever throttles a hidden
    // window or JS fails before signaling ready, reveal it after a short grace
    // so it can never remain invisibly stuck.
    let fallback_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(SETTINGS_SHOW_FALLBACK);
        let handle = fallback_app.clone();
        let _ = fallback_app.run_on_main_thread(move || {
            if let Some(window) = handle.get_webview_window(SETTINGS) {
                if !window.is_visible().unwrap_or(true) {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });
    });

    Ok(())
}

/// The settings page's `settings_ready`: its first paint is done, so the
/// window can be shown without flashing the webview's default white — the
/// one thing a dark-mode user would have seen. Only the settings window's
/// own page may trigger it.
pub(crate) fn settings_ready(window: &WebviewWindow<Rtauri>) {
    if window.label() != SETTINGS {
        return;
    }
    let _ = window.show();
    let _ = window.set_focus();
}

/// Applies the user's chosen theme (`"light"`, `"dark"`, or `"system"`) to the
/// native settings window chrome (title bar) and remembers it for future opens.
pub(crate) fn set_theme(app: &AppHandle<Rtauri>, theme: &str) {
    let parsed = match theme {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    };
    *app.state::<Shell>()
        .theme
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = parsed;
    if let Some(window) = app.get_webview_window(SETTINGS) {
        let _ = window.set_theme(parsed);
    }
}

fn ui_loop(app: AppHandle<Rtauri>, updates: Arc<Updater>) {
    // `None` forces one rebuild: the startup check may land while we run,
    // and with no provider keys the readings never change.
    let mut revision = None;
    loop {
        let sent = push_readings(&app, false);
        let current = updates.revision();
        let moved = revision != Some(current);
        if moved {
            revision = Some(current);
            let state = updates.state();
            let _ = app.emit(UPDATE_EVENT, update::view(&state));
            if !rebuild_menu(&app, state) {
                break;
            }
        }
        if let Some(snapshot) = sent {
            let text = crate::host::tooltip(&snapshot.usage, snapshot.startup_error.as_deref());
            if !set_tooltip(&app, text) {
                break;
            }
        }
        std::thread::sleep(UI_TICK);
    }
}

fn rebuild_menu(app: &AppHandle<Rtauri>, state: State) -> bool {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let Some(tray) = handle.tray_by_id(TRAY_ID) else {
            return;
        };
        match build_menu(&handle, &state) {
            Ok(menu) => {
                let _ = tray.set_menu(Some(menu));
            }
            Err(e) => eprintln!("maxtokens: rebuilding the tray menu failed: {e}"),
        }
    })
    .is_ok()
}

fn set_tooltip(app: &AppHandle<Rtauri>, text: String) -> bool {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Some(tray) = handle.tray_by_id(TRAY_ID) {
            let _ = tray.set_tooltip(Some(text));
        }
    })
    .is_ok()
}

/// Sends the readings to the page unless they match the last push (or
/// `force`). Returns the snapshot when anything was sent.
pub(crate) fn push_readings(app: &AppHandle<Rtauri>, force: bool) -> Option<Snapshot> {
    let shell = app.state::<Shell>();
    let snapshot = commands::snapshot(&shell.host);
    {
        let mut pushed = shell.pushed.lock().unwrap_or_else(|e| e.into_inner());
        if !force && pushed.as_ref() == Some(&snapshot) {
            return None;
        }
        *pushed = Some(snapshot.clone());
    }
    if let Err(e) = app.emit(USAGE_EVENT, snapshot.clone()) {
        eprintln!("maxtokens: sending the readings to the window failed: {e}");
    }
    Some(snapshot)
}
