//! Native Windows shell helpers: window styles, DWM, monitor/DPI queries,
//! optional `--debug` diagnostics and small conversions around the `windows`
//! crate. No GPUI views here.
//!
//! All mutating Win32 window operations (`set_alpha`, `place_window`,
//! `hide_window`, `activate`) are called on GPUI's main UI thread, matching
//! `Ray-lea/Argus`'s `shell/flyout.rs` pattern so cross-thread `SetWindowPos`
//! can never deadlock or stall fades.

pub mod flyout;
#[cfg_attr(debug_assertions, allow(dead_code))]
pub(crate) mod single_instance;
pub mod tray;
pub mod watchdog;

use std::ffi::c_void;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use gpui_kit::Window;
use maxtokens_logic::flyout::Rect;
use maxtokens_logic::prefs::Bounds as SavedBounds;
use raw_window_handle::RawWindowHandle;
use windows::core::{BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetAncestor, GetClassNameW, GetClientRect, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, SendMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WindowFromPoint,
    GA_ROOT, GWL_EXSTYLE, HTCAPTION, HWND_TOPMOST, LWA_ALPHA, SWP_FRAMECHANGED, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_RESTORE,
    WM_NCLBUTTONDOWN, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

static DEBUG_ENABLED: AtomicBool = AtomicBool::new(false);
static DEBUG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

/// Enables diagnostic logging for `--debug` / `MAXTOKENS_DEBUG=1`: attaches to
/// the parent terminal console (when launched from PowerShell/cmd) and also
/// opens `%LOCALAPPDATA%\MaxTokens\debug.log`.
pub fn enable_debug_logging() {
    DEBUG_ENABLED.store(true, Ordering::SeqCst);
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("MaxTokens");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("debug.log");
    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        *DEBUG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
    }
}

/// Logs one timestamped diagnostic line when `--debug` / `MAXTOKENS_DEBUG=1` is active.
pub fn diag(message: &str) {
    if !DEBUG_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let line = format!(
        "[{} pid={}] {message}",
        chrono::Local::now().format("%H:%M:%S%.3f"),
        std::process::id()
    );
    eprintln!("{line}");
    if let Ok(mut guard) = DEBUG_FILE.lock() {
        if let Some(file) = guard.as_mut() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }
}

/// A thread-safe `HWND`: the raw pointer type the `windows` crate uses is not
/// `Send`, so we store the numeric handle. Mutating Win32 window calls are
/// still kept on GPUI's UI thread; read-only queries (`GetWindowRect`,
/// `GetForegroundWindow`, `Shell_NotifyIconGetRect`) are safe cross-thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hwnd(isize);

unsafe impl Send for Hwnd {}
unsafe impl Sync for Hwnd {}

impl Hwnd {
    pub fn raw(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    pub fn is_valid(self) -> bool {
        !self.raw().is_invalid()
    }
}

/// The HWND behind a GPUI window.
pub fn hwnd_of(window: &Window) -> Option<Hwnd> {
    let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(Hwnd(win32.hwnd.get())),
        _ => None,
    }
}

pub fn rect_from(rect: RECT) -> Rect {
    Rect {
        x: rect.left,
        y: rect.top,
        w: rect.right - rect.left,
        h: rect.bottom - rect.top,
    }
}

/// The monitor's work area for a screen point, in physical pixels.
pub fn work_area_at(x: i32, y: i32) -> Option<Rect> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if monitor.is_invalid() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        Some(rect_from(info.rcWork))
    }
}

/// DPI scale (1.0 = 96 dpi) of the monitor containing a screen point.
pub fn scale_at(x: i32, y: i32) -> f64 {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if monitor.is_invalid() {
            return 1.0;
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() {
            return 1.0;
        }
        dpi_x as f64 / 96.0
    }
}

/// How far the client area sits inside the window's outer rect: the invisible
/// resize border / DWM shadow a borderless window still has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl FrameRect {
    pub fn location(self) -> maxtokens_logic::flyout::Frame {
        maxtokens_logic::flyout::Frame {
            left: self.left,
            top: self.top,
        }
    }
}

/// Reads the frame around a window (outer rect minus client rect, measured in
/// screen coordinates so a DPI switch is included).
pub fn frame_rect(hwnd: Hwnd) -> FrameRect {
    unsafe {
        let mut outer = RECT::default();
        let mut client = RECT::default();
        if GetWindowRect(hwnd.raw(), &mut outer).is_err()
            || GetClientRect(hwnd.raw(), &mut client).is_err()
        {
            return FrameRect::default();
        }
        let mut origin = POINT { x: 0, y: 0 };
        let _ = ClientToScreen(hwnd.raw(), &mut origin);
        FrameRect {
            left: origin.x - outer.left,
            top: origin.y - outer.top,
            right: outer.right - (origin.x + (client.right - client.left)),
            bottom: outer.bottom - (origin.y + (client.bottom - client.top)),
        }
    }
}

/// The window's outer rect in screen coordinates.
pub fn window_rect(hwnd: Hwnd) -> Option<Rect> {
    unsafe {
        let mut outer = RECT::default();
        GetWindowRect(hwnd.raw(), &mut outer)
            .ok()
            .map(|()| rect_from(outer))
    }
}

/// A window's visible bounds: the DWM extended frame (without the
/// invisible resize/shadow padding `GetWindowRect` includes), falling
/// back to the window rect.
fn visible_window_rect(hwnd: HWND) -> Option<Rect> {
    unsafe {
        let mut bounds = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut bounds as *mut RECT as *mut c_void,
            std::mem::size_of_val(&bounds) as u32,
        )
        .is_ok()
        {
            let rect = rect_from(bounds);
            if rect.w > 0 && rect.h > 0 {
                return Some(rect);
            }
        }
        let mut bounds = RECT::default();
        GetWindowRect(hwnd, &mut bounds)
            .ok()
            .map(|()| rect_from(bounds))
            .filter(|rect| rect.w > 0 && rect.h > 0)
    }
}

/// The hidden-icons overflow popup, if one is open over the tray icon (or
/// under the cursor): the standard Windows 11/10 overflow windows first,
/// then whatever window actually sits at the icon's centre inside the
/// work area (third-party shells), excluding the taskbar/desktop itself
/// and our own flyout.
pub fn overflow_window_rect(
    own_hwnd: Hwnd,
    icon: Option<Rect>,
    cursor: (f64, f64),
    work: Rect,
) -> Option<Rect> {
    for class in [
        "TopLevelWindowForOverflowXamlIsland",
        "NotifyIconOverflowWindow",
    ] {
        let mut wide: Vec<u16> = class.encode_utf16().collect();
        wide.push(0);
        let hwnd = unsafe { FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null()).ok() };
        let Some(hwnd) = hwnd else { continue };
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            continue;
        }
        let Some(rect) = visible_window_rect(hwnd) else {
            continue;
        };
        let over_icon = icon
            .is_some_and(|ic| rect.contains(f64::from(ic.center_x()), f64::from(ic.center_y())));
        if over_icon || rect.contains(cursor.0, cursor.1) {
            return Some(rect);
        }
    }
    let ic = icon?;
    let (cx, cy) = (ic.center_x(), ic.center_y());
    // An icon on the taskbar itself is not inside an overflow popup.
    if !work.contains(f64::from(cx), f64::from(cy)) {
        return None;
    }
    unsafe {
        let hit = WindowFromPoint(POINT { x: cx, y: cy });
        if hit.is_invalid() {
            return None;
        }
        let root = GetAncestor(hit, GA_ROOT);
        if root.is_invalid() || root == own_hwnd.raw() || !IsWindowVisible(root).as_bool() {
            return None;
        }
        let mut buffer = [0u16; 256];
        let len = GetClassNameW(root, &mut buffer);
        if len <= 0 {
            return None;
        }
        match String::from_utf16_lossy(&buffer[..len as usize]).as_str() {
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW" => return None,
            _ => {}
        }
        let rect = visible_window_rect(root)?;
        (rect.contains(f64::from(cx), f64::from(cy)) && rect.w < work.w && rect.h < work.h)
            .then_some(rect)
    }
}

/// Cursor position in physical pixels.
pub fn cursor_pos() -> (f64, f64) {
    let mut point = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    (f64::from(point.x), f64::from(point.y))
}

pub fn foreground_is(hwnd: Hwnd) -> bool {
    unsafe { GetForegroundWindow() == hwnd.raw() }
}

/// Adds the tool-window / topmost / layered bits the flyout needs. `WS_EX_LAYERED`
/// starts enabled at alpha 0 so the very first show is flash-free.
pub fn style_flyout(hwnd: Hwnd) {
    unsafe {
        let current = GetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE);
        let wanted = (current
            | (WS_EX_LAYERED.0 as isize)
            | (WS_EX_TOOLWINDOW.0 as isize)
            | (WS_EX_TOPMOST.0 as isize))
            & !(WS_EX_APPWINDOW.0 as isize);
        if wanted != current {
            SetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE, wanted);
        }
        let _ = SetWindowPos(
            hwnd.raw(),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    set_alpha(hwnd, Some(0));
    round_corners(hwnd);
}

/// DWM rounds the flyout on Windows 11; on Windows 10 the call fails harmlessly.
pub fn round_corners(hwnd: Hwnd) {
    unsafe {
        let preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd.raw(),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const c_void,
            std::mem::size_of_val(&preference) as u32,
        );
    }
}

/// Immersive dark title bar (settings window) and DWM dark-mode hints.
pub fn set_titlebar_theme(hwnd: Hwnd, dark: bool) {
    unsafe {
        let value = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(
            hwnd.raw(),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const _ as *const c_void,
            std::mem::size_of_val(&value) as u32,
        );
    }
}

/// Makes the window translucent to `Some(alpha)` (0–255), or opaque without
/// `WS_EX_LAYERED` when `None` (exact Argus `set_alpha_raw` pattern).
pub fn set_alpha(hwnd: Hwnd, alpha: Option<u8>) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE);
        let layered = style & (WS_EX_LAYERED.0 as isize) != 0;
        match alpha {
            Some(alpha) => {
                if !layered {
                    SetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE, style | (WS_EX_LAYERED.0 as isize));
                }
                let _ = SetLayeredWindowAttributes(hwnd.raw(), COLORREF(0), alpha, LWA_ALPHA);
            }
            None if layered => {
                SetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
            }
            None => {}
        }
    }
}

/// Moves the window's outer rect without changing its size (used before a
/// DPI transition so the frame is measured for the target monitor).
pub fn move_window(hwnd: Hwnd, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd.raw(),
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Moves the window's *outer* rect to `(x, y)` and gives its client area
/// `(client_w, client_h)` physical pixels, showing without activation (Argus
/// `shell/flyout.rs::place` pattern: always `SWP_NOACTIVATE | SWP_SHOWWINDOW`
/// on the UI thread; activation follows once painted).
pub fn place_window(hwnd: Hwnd, x: i32, y: i32, client_w: i32, client_h: i32, show: bool) {
    let frame = frame_rect(hwnd);
    let mut flags = SWP_NOACTIVATE;
    if show {
        flags |= SWP_SHOWWINDOW;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd.raw(),
            Some(HWND_TOPMOST),
            x,
            y,
            client_w + frame.left + frame.right,
            client_h + frame.top + frame.bottom,
            flags,
        );
    }
}

/// Places a normal (non-topmost) window's client rect at `bounds` (logical
/// screen coordinates scaled by `scale`) using `SetWindowPos` rather than
/// `SetWindowPlacement`, avoiding the top-taskbar workspace-coordinate offset.
pub fn place_normal_window(hwnd: Hwnd, bounds: SavedBounds, scale: f64, show: bool) {
    let client_x = (bounds.x * scale).round() as i32;
    let client_y = (bounds.y * scale).round() as i32;
    let client_w = (bounds.width * scale).round() as i32;
    let client_h = (bounds.height * scale).round() as i32;
    // Move once before reading the frame so a cross-DPI transition uses the
    // target monitor's border metrics.
    let frame = frame_rect(hwnd);
    move_window(hwnd, client_x - frame.left, client_y - frame.top);
    let frame = frame_rect(hwnd);
    let mut flags = SWP_NOZORDER;
    if show {
        flags |= SWP_SHOWWINDOW;
    } else {
        flags |= SWP_NOACTIVATE;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd.raw(),
            None,
            client_x - frame.left,
            client_y - frame.top,
            client_w + frame.left + frame.right,
            client_h + frame.top + frame.bottom,
            flags,
        );
    }
}

/// Restores a minimized window if needed and brings it to the foreground.
pub fn restore_and_activate(hwnd: Hwnd) {
    unsafe {
        if IsIconic(hwnd.raw()).as_bool() {
            let _ = ShowWindow(hwnd.raw(), SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd.raw());
    }
}

/// Current client rect in logical screen coordinates, or `None` while the
/// window is hidden or minimized (so bogus coordinates are never persisted).
pub fn client_bounds_logical(hwnd: Hwnd) -> Option<SavedBounds> {
    unsafe {
        if !IsWindowVisible(hwnd.raw()).as_bool() || IsIconic(hwnd.raw()).as_bool() {
            return None;
        }
        let mut client = RECT::default();
        if GetClientRect(hwnd.raw(), &mut client).is_err() {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        if !ClientToScreen(hwnd.raw(), &mut origin).as_bool() {
            return None;
        }
        let w = client.right - client.left;
        let h = client.bottom - client.top;
        if w <= 0 || h <= 0 {
            return None;
        }
        let scale = scale_at(origin.x + w / 2, origin.y + h / 2);
        Some(SavedBounds {
            x: (f64::from(origin.x) / scale).round(),
            y: (f64::from(origin.y) / scale).round(),
            width: (f64::from(w) / scale).round(),
            height: (f64::from(h) / scale).round(),
        })
    }
}

pub fn hide_window(hwnd: Hwnd) {
    unsafe {
        let _ = SetWindowPos(
            hwnd.raw(),
            None,
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Brings `hwnd` to the foreground (called on GPUI's UI thread).
pub fn activate(hwnd: Hwnd) {
    unsafe {
        let _ = SetForegroundWindow(hwnd.raw());
    }
}

/// Starts a native window drag from a GPUI mousedown on our custom titlebar
/// (the settings window has no native caption).
pub fn start_drag(hwnd: Hwnd) {
    unsafe {
        let _ = ReleaseCapture();
        SendMessageW(
            hwnd.raw(),
            WM_NCLBUTTONDOWN,
            Some(windows::Win32::Foundation::WPARAM(HTCAPTION as usize)),
            Some(windows::Win32::Foundation::LPARAM(0)),
        );
    }
}

/// Opens a URL in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let operation = HSTRING::from("open");
    let target = HSTRING::from(url);
    unsafe {
        let result = ShellExecuteW(
            None,
            &operation,
            &target,
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
        if result.0 as isize <= 32 {
            Err(format!("ShellExecuteW failed ({})", result.0 as isize))
        } else {
            Ok(())
        }
    }
}
