//! Native Windows shell helpers: window styles, DWM, monitor/DPI queries and
//! small conversions around the `windows` crate. No GPUI views here.
//!
//! The flyout is a GPUI window (GPUI owns the swap chain and input), but it
//! must behave like a tray flyout: a tool window that takes no taskbar slot,
//! topmost, non-activating on hover, rounded by DWM, shown over the tray icon
//! on the icon monitor's work area, and faded in without a white flash. That
//! is all Win32 work, kept here so `flyout.rs` can be read as the native half
//! of the story.

pub mod flyout;
#[cfg_attr(debug_assertions, allow(dead_code))]
pub(crate) mod single_instance;
pub mod tray;
pub mod watchdog;

use std::ffi::c_void;

use gpui_kit::Window;
use maxtokens_logic::flyout::Rect;
use raw_window_handle::RawWindowHandle;
use windows::core::{BOOL, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::AttachThreadInput;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, SendMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
    HTCAPTION, HWND_TOPMOST, LWA_ALPHA, SET_WINDOW_POS_FLAGS, SWP_FRAMECHANGED, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_SHOW,
    SW_SHOWNOACTIVATE, WM_NCLBUTTONDOWN, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST,
};

/// A thread-safe `HWND`: the raw pointer type the `windows` crate uses is not
/// `Send`, but every Win32 call here is made on the owning thread or is legal
/// cross-thread (posting messages, `GetWindowRect`, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hwnd(isize);

unsafe impl Send for Hwnd {}
unsafe impl Sync for Hwnd {}

impl Hwnd {
    pub fn from_raw(hwnd: HWND) -> Hwnd {
        Hwnd(hwnd.0 as isize)
    }

    pub fn raw(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    pub fn is_valid(self) -> bool {
        !self.raw().is_invalid()
    }
}

/// The HWND behind a GPUI window, if the platform exposes one (Windows always
/// does; the Linux test backend does not).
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
/// resize border / DWM shadow a borderless window still has. `place()` needs
/// left/top; sizing needs all four.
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
/// starts enabled at alpha 0 so the very first show is black-free.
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
    set_alpha(hwnd, 0);
    round_corners(hwnd);
}

/// DWM rounds the flyout on Windows 11; on Windows 10 the call fails harmlessly
/// and the page's own rounded surface still looks right.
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

/// Sets the whole-window alpha while `WS_EX_LAYERED` is on. Callers fade in
/// from 0 and clear the layered style once opaque.
pub fn set_alpha(hwnd: Hwnd, alpha: u8) {
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd.raw(), COLORREF(0), alpha, LWA_ALPHA);
    }
}

pub fn add_layered(hwnd: Hwnd) {
    unsafe {
        let current = GetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE);
        let wanted = current | (WS_EX_LAYERED.0 as isize);
        if wanted != current {
            SetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE, wanted);
        }
    }
}

/// Drops `WS_EX_LAYERED` (DWM's normal composition path is cheaper and lets
/// the DirectComposition swap chain present without an alpha blend).
pub fn clear_layered(hwnd: Hwnd) {
    unsafe {
        let current = GetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE);
        let wanted = current & !(WS_EX_LAYERED.0 as isize);
        if wanted != current {
            SetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE, wanted);
            let _ = SetWindowPos(
                hwnd.raw(),
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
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

/// Moves the window's *outer* rect to `(x, y)` (what
/// `flyout::place` returns) and gives its client area `(client_w, client_h)`
/// physical pixels, optionally showing the window. The frame is added back to
/// the size so the client area, not the shadow, is what the placement maths
/// sized.
pub fn place_window(
    hwnd: Hwnd,
    x: i32,
    y: i32,
    client_w: i32,
    client_h: i32,
    show: bool,
    no_activate: bool,
) {
    let frame = frame_rect(hwnd);
    let mut flags = SET_WINDOW_POS_FLAGS(0);
    if no_activate {
        flags |= SWP_NOACTIVATE;
    }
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
        if show && !no_activate {
            let _ = ShowWindow(hwnd.raw(), SW_SHOW);
        }
    }
}

pub fn show_no_activate(hwnd: Hwnd) {
    unsafe {
        let _ = ShowWindow(hwnd.raw(), SW_SHOWNOACTIVATE);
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

/// Brings `hwnd` to the foreground reliably even when invoked from a tray
/// click or a background thread while Explorer or a terminal holds focus.
pub fn activate(hwnd: Hwnd) {
    unsafe {
        let fg = GetForegroundWindow();
        let fg_tid = if !fg.is_invalid() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let target_tid = GetWindowThreadProcessId(hwnd.raw(), None);
        let attached = fg_tid != 0
            && target_tid != 0
            && fg_tid != target_tid
            && AttachThreadInput(fg_tid, target_tid, true).as_bool();
        let _ = BringWindowToTop(hwnd.raw());
        let _ = SetForegroundWindow(hwnd.raw());
        if attached {
            let _ = AttachThreadInput(fg_tid, target_tid, false);
        }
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
