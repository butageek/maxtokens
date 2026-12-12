//! The native Windows tray icon, following `Ray-lea/Argus`'s `shell/tray.rs`
//! + `shell/gdi_icon.rs` (`NativeTray`) + `shell/tray_identity.rs` pattern:
//!
//! * Attached directly to GPUI's pre-warmed flyout window `HWND` (already
//!   pumping Win32 messages on GPUI's UI thread) — no separate hidden window
//!   thread to desync or starve.
//! * Stable per-executable-path `GUID` (`NIF_GUID`) derived via SHA-256 so
//!   Windows keeps the icon's identity and `Shell_NotifyIconGetRect` finds it.
//! * Embedded `.ico` resources loaded with `LoadImageW(..., LR_SHARED)` (ID 2
//!   = `assets/tray.ico`, fallback ID 1 = `assets/icon.ico`, fallback stock
//!   icon) — zero `%TEMP%` file writes.
//! * Dedicated low-priority worker thread with a `Mutex + Condvar` coalescer
//!   running `Shell_NotifyIconW` (`NIM_ADD` / `NIM_MODIFY` fallback +
//!   `NOTIFYICON_VERSION_4` + `NIM_DELETE` on shutdown), so a stalled Explorer
//!   never blocks polling or GPUI frames.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use maxtokens_logic::flyout::Rect;
use maxtokens_logic::host::menu_lines;
use maxtokens_logic::update::Updater;
use sha2::{Digest, Sha256};
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconGetRect, Shell_NotifyIconW, NIF_GUID, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_POPUPCLOSE, NIN_POPUPOPEN, NOTIFYICONDATAW,
    NOTIFYICONIDENTIFIER, NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, DestroyMenu, GetCursorPos,
    GetSystemMetrics, LoadIconW, LoadImageW, PostMessageW, RegisterWindowMessageW,
    SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION, IMAGE_ICON, LR_SHARED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSGFLT_ALLOW, SM_CXSMICON, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WM_APP, WM_CONTEXTMENU, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NULL, WM_RBUTTONUP,
};

use crate::app::AppEvent;
use crate::shell::watchdog::WatchdogEvent;
use crate::shell::{diag, rect_from, Hwnd};

/// Tray icon identifier.
const TRAY_ID: u32 = 1;
/// Callback message delivered to the subclassed GPUI flyout HWND.
pub const TRAY_MESSAGE: u32 = WM_APP + 82;

static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

pub fn taskbar_created_message() -> u32 {
    *TASKBAR_CREATED.get_or_init(|| unsafe {
        let name = HSTRING::from("TaskbarCreated");
        RegisterWindowMessageW(&name)
    })
}

/// Stable tray identity for one executable path (Argus `tray_identity.rs` pattern).
fn tray_guid(executable: &Path) -> GUID {
    let mut path: Vec<u16> = executable
        .as_os_str()
        .encode_wide()
        .map(|unit| match unit {
            47 => 92,
            65..=90 => unit + 32,
            _ => unit,
        })
        .collect();
    if path.starts_with(&[92, 92, 63, 92, 117, 110, 99, 92]) {
        path.drain(..6);
        path[0] = 92;
    } else if path.starts_with(&[92, 92, 63, 92]) {
        path.drain(..4);
    }
    let mut hash = Sha256::new();
    hash.update(b"com.butageek.maxtokens.tray.v1\0");
    for unit in path {
        hash.update(unit.to_le_bytes());
    }
    let mut bytes: [u8; 16] = hash.finalize()[..16].try_into().expect("SHA-256 prefix");
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    GUID::from_u128(u128::from_be_bytes(bytes))
}

struct WorkerState {
    tooltip: String,
    generation: u64,
    revision: u64,
    synced: bool,
    closed: bool,
    done: bool,
}

/// Tray runtime attached to the GPUI flyout HWND.
pub struct TrayRuntime {
    hwnd: Hwnd,
    guid: GUID,
    version_4: AtomicBool,
    menu_open: AtomicBool,
    app_tx: async_channel::Sender<AppEvent>,
    watchdog_tx: Sender<WatchdogEvent>,
    updater: Arc<Updater>,
    shared: Arc<(Mutex<WorkerState>, Condvar)>,
}

pub type TrayHandle = Arc<TrayRuntime>;

impl TrayRuntime {
    /// Attaches the tray icon to `hwnd` (GPUI's pre-warmed flyout HWND) and
    /// spawns the low-priority `Shell_NotifyIconW` worker thread.
    pub fn attach(
        hwnd: Hwnd,
        app_tx: async_channel::Sender<AppEvent>,
        watchdog_tx: Sender<WatchdogEvent>,
        updater: Arc<Updater>,
    ) -> TrayHandle {
        let task_created = taskbar_created_message();
        unsafe {
            if task_created != 0 {
                let _ = ChangeWindowMessageFilterEx(hwnd.raw(), task_created, MSGFLT_ALLOW, None);
            }
            let _ = ChangeWindowMessageFilterEx(hwnd.raw(), TRAY_MESSAGE, MSGFLT_ALLOW, None);
        }
        let exe = std::env::current_exe().unwrap_or_default();
        let guid = tray_guid(&exe);
        diag(&format!(
            "tray::attach hwnd={:?} guid={guid:?} exe={}",
            hwnd.raw(),
            exe.display()
        ));

        let shared = Arc::new((
            Mutex::new(WorkerState {
                tooltip: "MaxTokens".into(),
                generation: 0,
                revision: 1,
                synced: false,
                closed: false,
                done: false,
            }),
            Condvar::new(),
        ));

        let runtime = Arc::new(TrayRuntime {
            hwnd,
            guid,
            version_4: AtomicBool::new(false),
            menu_open: AtomicBool::new(false),
            app_tx,
            watchdog_tx,
            updater,
            shared: Arc::clone(&shared),
        });

        let worker_runtime = Arc::clone(&runtime);
        let spawned = std::thread::Builder::new()
            .name("maxtokens-tray".into())
            .spawn(move || worker_loop(worker_runtime));
        if let Err(e) = spawned {
            diag(&format!("tray::attach worker spawn failed: {e}"));
        }

        runtime
    }

    /// Publishes the newest tooltip; coalesced by the worker thread.
    pub fn set_tooltip(&self, tooltip: String) {
        let mut state = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed {
            return;
        }
        if state.tooltip == tooltip && state.synced {
            return;
        }
        state.tooltip = tooltip;
        state.synced = false;
        state.revision = state.revision.wrapping_add(1);
        drop(state);
        self.shared.1.notify_one();
    }

    /// Re-adds the icon after Explorer restarts (`TaskbarCreated`).
    pub fn recreate(&self) {
        diag("tray::recreate (TaskbarCreated)");
        let mut state = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed {
            return;
        }
        state.generation = state.generation.wrapping_add(1);
        state.synced = false;
        state.revision = state.revision.wrapping_add(1);
        drop(state);
        self.shared.1.notify_one();
    }

    /// The icon's screen rect from the shell, physical pixels.
    pub fn icon_rect(&self) -> Option<Rect> {
        if !self.hwnd.is_valid() {
            return None;
        }
        let identifier = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.hwnd.raw(),
            uID: TRAY_ID,
            guidItem: self.guid,
        };
        unsafe { Shell_NotifyIconGetRect(&identifier).ok().map(rect_from) }
    }

    /// Handles `TRAY_MESSAGE` on GPUI's UI thread (invoked from the HWND subclass).
    pub fn handle_callback(&self, hwnd: HWND, lparam: LPARAM) {
        let event = (lparam.0 as u32) & 0xFFFF;
        let v4 = self.version_4.load(Ordering::Relaxed);
        match event {
            WM_MOUSEMOVE | NIN_POPUPOPEN => {
                if !self.menu_open.load(Ordering::Relaxed) {
                    let _ = self.watchdog_tx.send(WatchdogEvent::TrayEnter);
                }
            }
            NIN_POPUPCLOSE => {
                let _ = self.watchdog_tx.send(WatchdogEvent::TrayLeave);
            }
            WM_LBUTTONUP => {
                diag("tray: left-click");
                let _ = self.watchdog_tx.send(WatchdogEvent::TrayClick);
            }
            WM_CONTEXTMENU if v4 => {
                diag("tray: context menu (v4)");
                let _ = self.watchdog_tx.send(WatchdogEvent::Dismiss);
                self.show_menu(hwnd);
            }
            WM_RBUTTONUP if !v4 => {
                diag("tray: right-click menu");
                let _ = self.watchdog_tx.send(WatchdogEvent::Dismiss);
                self.show_menu(hwnd);
            }
            _ => {}
        }
    }

    /// Shows the native Win32 right-click context menu on the UI thread.
    fn show_menu(&self, hwnd: HWND) {
        let lines = menu_lines(&self.updater.state());
        let menu = unsafe { CreatePopupMenu() }.unwrap_or_default();
        if menu.is_invalid() {
            return;
        }
        let mut ids: Vec<(u16, &'static str)> = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            unsafe {
                if line.id.is_empty() && line.text == "─" {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                } else {
                    let id = (index + 1) as u16;
                    let flags = if line.id.is_empty() || !line.enabled {
                        MF_STRING | MF_GRAYED
                    } else {
                        MF_STRING
                    };
                    let text = HSTRING::from(line.text.as_str());
                    let _ = AppendMenuW(menu, flags, id as usize, &text);
                    if !line.id.is_empty() {
                        ids.push((id, line.id));
                    }
                }
            }
        }
        let mut point = POINT::default();
        self.menu_open.store(true, Ordering::SeqCst);
        unsafe {
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(hwnd);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                Some(0),
                hwnd,
                None,
            )
            .0;
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            self.menu_open.store(false, Ordering::SeqCst);
            if command != 0 {
                if let Some((_, action)) = ids.iter().find(|(id, _)| *id as i32 == command) {
                    self.dispatch_menu(action);
                }
            }
        }
    }

    fn dispatch_menu(&self, action: &str) {
        diag(&format!("tray menu action: {action}"));
        match action {
            "open" => {
                let _ = self.watchdog_tx.send(WatchdogEvent::Open);
            }
            "settings" => {
                let _ = self.app_tx.try_send(AppEvent::OpenSettings);
            }
            "check-updates" => {
                let _ = self.app_tx.try_send(AppEvent::CheckUpdates);
            }
            "install-update" => {
                let _ = self.app_tx.try_send(AppEvent::InstallUpdate);
            }
            "releases-page" => {
                let _ = self.app_tx.try_send(AppEvent::ReleasesPage);
            }
            "quit" => {
                let _ = self.app_tx.try_send(AppEvent::Quit);
            }
            _ => {}
        }
    }

    /// Removes the tray icon and stops the worker within `budget`.
    pub fn shutdown(&self, budget: Duration) {
        let until = Instant::now() + budget;
        let mut state = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        self.shared.1.notify_all();
        while !state.done && Instant::now() < until {
            let remaining = until.saturating_duration_since(Instant::now());
            state = self
                .shared
                .1
                .wait_timeout(state, remaining)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

/// Loads the tray icon from the exe's embedded Win32 resources (ID 2 =
/// `assets/tray.ico`, fallback ID 1 = `assets/icon.ico`, fallback stock app
/// icon) with `LR_SHARED` (exact Argus `base_tray_icon()` recipe, zero temp
/// files).
fn load_tray_icon() -> HICON {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    if let Ok(module) = unsafe { GetModuleHandleW(None) } {
        let instance: HINSTANCE = module.into();
        for id in [2usize, 1usize] {
            let loaded = unsafe {
                LoadImageW(
                    Some(instance),
                    PCWSTR(std::ptr::without_provenance(id)),
                    IMAGE_ICON,
                    size,
                    size,
                    LR_SHARED,
                )
            };
            if let Ok(handle) = loaded {
                let hicon = HICON(handle.0);
                if !hicon.is_invalid() {
                    diag(&format!(
                        "tray: loaded embedded icon resource id={id} size={size}"
                    ));
                    return hicon;
                }
            }
        }
    }
    diag("tray: falling back to IDI_APPLICATION");
    unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
}

fn base_data(hwnd: Hwnd, guid: GUID) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd.raw(),
        uID: TRAY_ID,
        uFlags: NIF_GUID,
        guidItem: guid,
        ..Default::default()
    }
}

fn fill_wide(field: &mut [u16], text: &str) {
    let mut at = 0;
    for ch in text.chars() {
        let mut buf = [0u16; 2];
        let units = ch.encode_utf16(&mut buf);
        if at + units.len() >= field.len() {
            break;
        }
        field[at..at + units.len()].copy_from_slice(units);
        at += units.len();
    }
    if let Some(end) = field.get_mut(at) {
        *end = 0;
    }
}

fn worker_loop(runtime: TrayHandle) {
    let com_ok = unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok()
    };

    let icon = load_tray_icon();
    let mut applied = 0u64;
    let mut generation: Option<u64> = None;

    loop {
        let (tooltip, want_gen, closed, rev) = {
            let mut state = runtime.shared.0.lock().unwrap_or_else(|e| e.into_inner());
            while !state.closed && state.revision == applied {
                state = runtime
                    .shared
                    .1
                    .wait(state)
                    .unwrap_or_else(|e| e.into_inner());
            }
            (
                state.tooltip.clone(),
                state.generation,
                state.closed,
                state.revision,
            )
        };

        if closed {
            let data = base_data(runtime.hwnd, runtime.guid);
            let removed = unsafe { Shell_NotifyIconW(NIM_DELETE, &data).as_bool() };
            diag(&format!("tray: NIM_DELETE -> {removed}"));
            break;
        }

        applied = rev;
        let mut data = base_data(runtime.hwnd, runtime.guid);
        // Deliberately omit NIF_SHOWTIP: under NOTIFYICON_VERSION_4, Explorer
        // suppresses the standard hover tooltip box so it never covers the
        // flyout, while NIF_TIP still names the icon for Taskbar Settings.
        data.uFlags |= NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = icon;
        fill_wide(&mut data.szTip, &tooltip);

        let known = generation == Some(want_gen);
        let (first, retry) = if known {
            (NIM_MODIFY, NIM_ADD)
        } else {
            (NIM_ADD, NIM_MODIFY)
        };
        let added = unsafe {
            if Shell_NotifyIconW(first, &data).as_bool() {
                Some(!known)
            } else if Shell_NotifyIconW(retry, &data).as_bool() {
                Some(known)
            } else {
                let err = GetLastError();
                diag(&format!(
                    "tray: Shell_NotifyIconW failed (first={first:?}, retry={retry:?}, last_error={err:?})"
                ));
                None
            }
        };

        let ok = match added {
            Some(was_added) => {
                if was_added {
                    let mut version = base_data(runtime.hwnd, runtime.guid);
                    version.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    let v4 = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &version).as_bool() };
                    runtime.version_4.store(v4, Ordering::Relaxed);
                    diag(&format!("tray: NIM_ADD ok (version_4={v4})"));
                }
                generation = Some(want_gen);
                true
            }
            None => {
                generation = None;
                false
            }
        };

        let mut state = runtime.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        if state.revision == applied {
            state.synced = ok;
        }
        drop(state);

        if !ok {
            std::thread::sleep(Duration::from_millis(500));
            let mut state = runtime.shared.0.lock().unwrap_or_else(|e| e.into_inner());
            if !state.closed {
                state.revision = state.revision.wrapping_add(1);
                runtime.shared.1.notify_one();
            }
        }
    }

    if com_ok {
        unsafe { CoUninitialize() };
    }
    runtime
        .shared
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .done = true;
    runtime.shared.1.notify_all();
}
