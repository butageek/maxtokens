//! The native Windows tray icon.
//!
//! Two dedicated threads keep `explorer.exe` out of the app's way:
//!
//! * **message thread** — owns a hidden top-level window (findable by
//!   `FindWindow`, so a second launch and `--quit` can reach it), receives
//!   `Shell_NotifyIconW` callbacks, tracks icon hover/leave with
//!   `TrackMouseEvent`, shows the right-click menu, and re-adds the icon when
//!   Explorer restarts (`TaskbarCreated`).
//! * **icon thread** — a latest-state coalescer (`Mutex` + `Condvar`): the UI
//!   (and the message thread on `TaskbarCreated`) only publishes the newest
//!   tooltip/add request; the icon thread makes the `Shell_NotifyIconW` call.
//!   A stalled shell therefore never blocks the frame loop or the polling
//!   threads, and a burst of tooltip changes costs one update.
//!
//! The menu is rebuilt from `maxtokens_logic::host::menu_lines` every time it
//! opens, so the updater state is never stale. Menu actions become
//! [`AppEvent`]s (handled on the UI thread) or a tray-hover
//! [`WatchdogEvent`].

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use maxtokens_logic::flyout::Rect;
use maxtokens_logic::host::menu_lines;
use maxtokens_logic::update::Updater;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconGetRect, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreateIconFromResourceEx, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW, GetCursorPos,
    GetMessageW, GetSystemMetrics, LoadIconW, LoadImageW, PostMessageW, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu, TranslateMessage,
    HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    MSGFLT_ALLOW, SM_CXSMICON, SM_CYSMICON, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
    WM_CLOSE, WM_DESTROY, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_OVERLAPPED,
};

use crate::app::AppEvent;
use crate::shell::watchdog::WatchdogEvent;
use crate::shell::{rect_from, Hwnd};

/// Hidden window class. A second launch (`shell::single_instance`) and the
/// install/uninstall scripts find it with `FindWindow`.
pub const TRAY_CLASS: &str = "MaxTokens.Tray.v1";
/// Icon id inside the tray.
const TRAY_ID: u32 = 1;
/// Mouse callbacks (`NOTIFYICON_VERSION_4`).
const WM_TRAY_CALLBACK: u32 = WM_APP + 0x10;

/// The icon's rect from the shell, physical pixels. `None` when the icon is
/// in the overflow area and Explorer cannot report it.
pub fn icon_rect(tray_hwnd: Hwnd) -> Option<Rect> {
    if !tray_hwnd.is_valid() {
        return None;
    }
    let identifier = NOTIFYICONIDENTIFIER {
        cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: tray_hwnd.raw(),
        uID: TRAY_ID,
        guidItem: windows::core::GUID::zeroed(),
    };
    unsafe { Shell_NotifyIconGetRect(&identifier).ok().map(rect_from) }
}

/// Latest tooltip / visibility request, coalesced for the icon thread.
struct NotifyState {
    tooltip: String,
    /// Whether `NIM_ADD` has already succeeded at least once.
    added: bool,
    /// The icon must be (re)added: initial add failed or Explorer restarted.
    need_add: bool,
    stop: bool,
    revision: u64,
}

/// The tray handle shared with the UI and the watchdog. Dropping it does not
/// stop the threads; [`TrayRuntime::shutdown`] does that explicitly (it must
/// remove the icon before the process exits, or Windows leaves a ghost).
pub struct TrayRuntime {
    tray_hwnd: AtomicIsize,
    tray_icon: AtomicIsize,
    app_tx: Sender<AppEvent>,
    watchdog_tx: Sender<WatchdogEvent>,
    updater: Arc<Updater>,
    state: Mutex<NotifyState>,
    wake: Condvar,
    icon_thread: Mutex<Option<JoinHandle<()>>>,
    message_thread: Mutex<Option<JoinHandle<()>>>,
}

pub type TrayHandle = Arc<TrayRuntime>;

impl TrayRuntime {
    pub fn tray_hwnd(&self) -> Hwnd {
        Hwnd::from_raw(HWND(self.tray_hwnd.load(Ordering::Acquire) as *mut c_void))
    }

    fn tray_icon(&self) -> HICON {
        HICON(self.tray_icon.load(Ordering::Acquire) as *mut c_void)
    }

    /// Publishes the newest tooltip. Cheap and thread-safe; the icon thread
    /// applies the latest value on its own schedule.
    pub fn set_tooltip(&self, tooltip: String) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.tooltip == tooltip {
            return;
        }
        state.tooltip = tooltip;
        state.revision = state.revision.wrapping_add(1);
        drop(state);
        self.wake.notify_one();
    }

    fn mark_icon_missing(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.need_add = true;
        state.revision = state.revision.wrapping_add(1);
        drop(state);
        self.wake.notify_one();
    }

    /// Stops both threads and removes the icon. Safe to call once at shutdown.
    pub fn shutdown(&self) {
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.stop = true;
            state.revision = state.revision.wrapping_add(1);
        }
        self.wake.notify_all();
        let hwnd = self.tray_hwnd();
        if hwnd.is_valid() {
            unsafe {
                let _ = PostMessageW(Some(hwnd.raw()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self
            .icon_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = handle.join();
        }
        if let Some(handle) = self
            .message_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

/// Starts the tray. The icon appears asynchronously once the hidden window
/// exists; the tooltip starts as "MaxTokens".
pub fn start(
    app_tx: Sender<AppEvent>,
    watchdog_tx: Sender<WatchdogEvent>,
    updater: Arc<Updater>,
) -> Result<TrayHandle, String> {
    let runtime = Arc::new(TrayRuntime {
        tray_hwnd: AtomicIsize::new(0),
        tray_icon: AtomicIsize::new(0),
        app_tx,
        watchdog_tx,
        updater,
        state: Mutex::new(NotifyState {
            tooltip: "MaxTokens".into(),
            added: false,
            need_add: true,
            stop: false,
            revision: 0,
        }),
        wake: Condvar::new(),
        icon_thread: Mutex::new(None),
        message_thread: Mutex::new(None),
    });

    let (ready_tx, ready_rx) = mpsc::channel::<Result<Hwnd, String>>();
    let message_runtime = Arc::clone(&runtime);
    let message_thread = std::thread::Builder::new()
        .name("maxtokens-tray".into())
        .spawn(move || message_loop(message_runtime, ready_tx))
        .map_err(|e| format!("cannot start the tray thread: {e}"))?;
    *runtime
        .message_thread
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(message_thread);

    let hwnd = ready_rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| "the tray window did not appear".to_string())??;
    runtime.tray_hwnd.store(hwnd.0, Ordering::Release);

    let icon_runtime = Arc::clone(&runtime);
    let icon_thread = std::thread::Builder::new()
        .name("maxtokens-tray-icon".into())
        .spawn(move || icon_loop(icon_runtime))
        .map_err(|e| format!("cannot start the tray icon thread: {e}"))?;
    *runtime
        .icon_thread
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(icon_thread);

    Ok(runtime)
}

/// The message thread: window, callbacks, hover tracking, context menu.
fn message_loop(runtime: TrayHandle, ready: Sender<Result<Hwnd, String>>) {
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let instance = match GetModuleHandleW(None) {
            Ok(instance) => instance,
            Err(e) => {
                let _ = ready.send(Err(format!("GetModuleHandleW failed: {e}")));
                if com_ok {
                    CoUninitialize();
                }
                return;
            }
        };
        let class_name = HSTRING::from(TRAY_CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        let atom = RegisterClassW(&wc);
        if atom == 0 {
            let error = windows::core::Error::from_thread();
            // A previous registration in this process is fine; nothing else is.
            if error.code().0 as u32 != 1410 {
                let _ = ready.send(Err(format!("RegisterClassW failed: {error}")));
                if com_ok {
                    CoUninitialize();
                }
                return;
            }
        }
        let task_created = *TASK_CREATED.get_or_init(|| {
            let name = HSTRING::from("TaskbarCreated");
            RegisterWindowMessageW(&name)
        });
        let hwnd = match CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            &class_name,
            &HSTRING::from("MaxTokens"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(e) => {
                let _ = ready.send(Err(format!("CreateWindowExW failed: {e}")));
                if com_ok {
                    CoUninitialize();
                }
                return;
            }
        };
        if task_created != 0 {
            let _ = ChangeWindowMessageFilterEx(hwnd, task_created, MSGFLT_ALLOW, None);
        }
        if TRAY_RUNTIME.set(Arc::clone(&runtime)).is_err() {
            let _ = ready.send(Err("the tray runtime was already published".into()));
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
            if com_ok {
                CoUninitialize();
            }
            return;
        }

        // Load the tray icon from memory (zero %TEMP% file writes) and register
        // it directly on the HWND's owning thread right away.
        let icon = load_tray_icon(HINSTANCE(instance.0));
        runtime.tray_icon.store(icon.0 as isize, Ordering::Release);
        let mut nid = base_notify_data(Hwnd::from_raw(hwnd), icon);
        copy_wide(&mut nid.szTip, "MaxTokens");
        if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
            let mut state = runtime.state.lock().unwrap_or_else(|e| e.into_inner());
            state.added = true;
            state.need_add = false;
        }

        let _ = ready.send(Ok(Hwnd::from_raw(hwnd)));

        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        if !icon.is_invalid() {
            let _ = DestroyIcon(icon);
        }
        if com_ok {
            CoUninitialize();
        }
    }
}

/// The icon thread: waits for the newest tooltip/add request and applies it.
fn icon_loop(runtime: TrayHandle) {
    // This thread must never compete with the GPUI frame loop or the polling
    // threads when Explorer is busy.
    let com_ok = unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok()
    };
    let hwnd = {
        let mut waited = 0u32;
        loop {
            let hwnd = runtime.tray_hwnd();
            if hwnd.is_valid() || waited > 100 {
                break hwnd;
            }
            waited += 1;
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    if !hwnd.is_valid() {
        if com_ok {
            unsafe { CoUninitialize() };
        }
        return;
    }
    let icon = runtime.tray_icon();
    let mut applied = {
        let state = runtime.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.added && !state.need_add {
            state.revision
        } else {
            u64::MAX
        }
    };
    loop {
        let (tooltip, added, need_add, stop, revision) = {
            let mut state = runtime.state.lock().unwrap_or_else(|e| e.into_inner());
            while state.revision == applied && !state.stop {
                state = runtime.wake.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            (
                state.tooltip.clone(),
                state.added,
                state.need_add,
                state.stop,
                state.revision,
            )
        };
        if stop {
            if added {
                let mut nid = base_notify_data(hwnd, icon);
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                }
                let _ = &mut nid;
            }
            if com_ok {
                unsafe { CoUninitialize() };
            }
            return;
        }
        applied = revision;
        let mut nid = base_notify_data(hwnd, icon);
        copy_wide(&mut nid.szTip, &tooltip);
        unsafe {
            if !added || need_add {
                let ok = Shell_NotifyIconW(NIM_ADD, &nid);
                if !ok.as_bool() {
                    // Explorer may not be ready yet; retry on the next wake.
                    let mut state = runtime.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.need_add = true;
                    state.revision = state.revision.wrapping_add(1);
                    drop(state);
                    runtime.wake.notify_one();
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
                if let Ok(mut state) = runtime.state.lock() {
                    state.added = true;
                    state.need_add = false;
                }
            } else {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
    }
}

fn base_notify_data(hwnd: Hwnd, icon: HICON) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd.raw(),
        uID: TRAY_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: icon,
        ..Default::default()
    }
}

/// Copies a Rust string into a fixed wide buffer, truncating at UTF-16
/// boundaries and stopping one unit short of the terminator.
fn copy_wide(buffer: &mut [u16], text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let limit = buffer.len().saturating_sub(1);
    for (slot, unit) in buffer.iter_mut().zip(units.iter()).take(limit) {
        *slot = *unit;
    }
}

/// Picks the PNG frame from `assets/tray.ico` closest to `desired` px and
/// builds a 32-bit RGBA `HICON` directly in memory (zero `%TEMP%` file writes).
/// Falls back to the exe's embedded `assets/icon.ico` resource, then the stock
/// application icon.
fn load_tray_icon(instance: HINSTANCE) -> HICON {
    const ICON: &[u8] = include_bytes!("../../../assets/tray.ico");
    let cx = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let cy = unsafe { GetSystemMetrics(SM_CYSMICON) }.max(16);
    if let Some(frame) = select_ico_frame(ICON, cx as u32) {
        if let Ok(hicon) =
            unsafe { CreateIconFromResourceEx(frame, true, 0x0003_0000, cx, cy, LR_DEFAULTCOLOR) }
        {
            if !hicon.is_invalid() {
                return hicon;
            }
        }
    }
    // Fallback 1: the exe's own embedded icon resource (ID 1 from winresource).
    if let Ok(handle) = unsafe {
        LoadImageW(
            Some(instance),
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
    } {
        let hicon = HICON(handle.0);
        if !hicon.is_invalid() {
            return hicon;
        }
    }
    unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
}

/// Selects the best matching image slice from an in-memory `.ico` container.
fn select_ico_frame(ico: &[u8], desired: u32) -> Option<&[u8]> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if count == 0 || ico.len() < 6 + count * 16 {
        return None;
    }
    let mut best: Option<(u32, &[u8])> = None;
    for i in 0..count {
        let off = 6 + i * 16;
        let raw_w = ico[off] as u32;
        let w = if raw_w == 0 { 256 } else { raw_w };
        let size =
            u32::from_le_bytes([ico[off + 8], ico[off + 9], ico[off + 10], ico[off + 11]]) as usize;
        let data_off =
            u32::from_le_bytes([ico[off + 12], ico[off + 13], ico[off + 14], ico[off + 15]])
                as usize;
        let Some(slice) = ico.get(data_off..data_off.checked_add(size)?) else {
            continue;
        };
        best = match best {
            None => Some((w, slice)),
            Some((bw, bs)) => {
                // Prefer the smallest frame >= desired; otherwise the largest available.
                let better = match (w >= desired, bw >= desired) {
                    (true, false) => true,
                    (false, true) => false,
                    (true, true) => w < bw,
                    (false, false) => w > bw,
                };
                if better {
                    Some((w, slice))
                } else {
                    Some((bw, bs))
                }
            }
        };
    }
    best.map(|(_, slice)| slice)
}

static TRAY_RUNTIME: std::sync::OnceLock<TrayHandle> = std::sync::OnceLock::new();
static TASK_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(runtime) = TRAY_RUNTIME.get() else {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    if message == WM_TRAY_CALLBACK {
        let mouse = (lparam.0 as u32) & 0xFFFF;
        match mouse {
            WM_MOUSEMOVE => {
                // Explorer does not deliver WM_MOUSELEAVE on a hidden tray
                // callback HWND; the watchdog deduplicates repeated moves
                // while its hover deadline is already armed and checks the
                // real cursor position when the timer fires.
                let _ = runtime.watchdog_tx.send(WatchdogEvent::TrayEnter);
            }
            WM_LBUTTONUP => {
                let _ = runtime.watchdog_tx.send(WatchdogEvent::TrayClick);
            }
            WM_RBUTTONUP => {
                let _ = runtime.watchdog_tx.send(WatchdogEvent::Dismiss);
                show_menu(hwnd, runtime);
            }
            _ => {}
        }
        return LRESULT(0);
    }
    if message == crate::shell::single_instance::WM_MAXTOKENS_OPEN {
        let _ = runtime.app_tx.send(AppEvent::OpenFlyout);
        return LRESULT(0);
    }
    if message == crate::shell::single_instance::WM_MAXTOKENS_QUIT {
        let _ = runtime.app_tx.send(AppEvent::Quit);
        return LRESULT(0);
    }
    if TASK_CREATED
        .get()
        .is_some_and(|created| *created == message)
    {
        runtime.mark_icon_missing();
        return LRESULT(0);
    }
    match message {
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// Shows the right-click menu at the cursor and dispatches the chosen line.
fn show_menu(hwnd: HWND, runtime: &TrayHandle) {
    let lines = menu_lines(&runtime.updater.state());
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
        if command != 0 {
            if let Some((_, action)) = ids.iter().find(|(id, _)| *id as i32 == command) {
                dispatch_menu(action, runtime);
            }
        }
    }
}

fn dispatch_menu(action: &str, runtime: &TrayHandle) {
    match action {
        "open" => {
            let _ = runtime.app_tx.send(AppEvent::OpenFlyout);
        }
        "settings" => {
            let _ = runtime.app_tx.send(AppEvent::OpenSettings);
        }
        "check-updates" => {
            let _ = runtime.app_tx.send(AppEvent::CheckUpdates);
        }
        "install-update" => {
            let _ = runtime.app_tx.send(AppEvent::InstallUpdate);
        }
        "releases-page" => {
            let _ = runtime.app_tx.send(AppEvent::ReleasesPage);
        }
        "quit" => {
            let _ = runtime.app_tx.send(AppEvent::Quit);
        }
        _ => {}
    }
}
