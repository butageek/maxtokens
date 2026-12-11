//! The pre-warmed GPUI flyout window, performed in Win32.
//!
//! GPUI owns the swap chain, the scene and input; this module owns the parts a
//! tray flyout needs from Windows: a tool window that never takes a taskbar
//! slot, DWM rounded corners, a layered alpha fade so the first frame is never
//! a white flash, `WM_MOUSEACTIVATE -> MA_NOACTIVATE` while hover-open (so the
//! app the user is working in keeps focus), and placement over the tray icon
//! from `maxtokens_logic::flyout::place` including the invisible frame and the
//! monitor's fractional DPI.
//!
//! The window is created once, hidden, and kept alive: showing it is a
//! `SetWindowPos` and an alpha fade, not a window construction.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use maxtokens_logic::flyout::{fit_height, physical, place, GAP, WIDTH};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, WM_MOUSEACTIVATE,
};

use crate::shell::tray::{self, TrayHandle};
use crate::shell::{
    activate, add_layered, clear_layered, frame_rect, hide_window, place_window, round_corners,
    scale_at, set_alpha, style_flyout, window_rect, work_area_at, Hwnd,
};

const SUBCLASS_ID: usize = 0x4d58_5453; // "MXTS"

/// The native half of the flyout.
pub struct FlyoutWindow {
    hwnd: Hwnd,
    tray: TrayHandle,
    /// Current client height in logical pixels (the views measured it).
    height: Mutex<f64>,
    visible: AtomicBool,
    /// Hover-opened: `WM_MOUSEACTIVATE` must return `MA_NOACTIVATE`.
    passive: AtomicBool,
    /// Monotonic generation cancelling any in-flight `fade_in` thread when
    /// the flyout hides or shows again within the 120 ms fade window.
    fade_gen: Arc<AtomicU64>,
}

impl FlyoutWindow {
    /// Styles the freshly created hidden GPUI window and installs the
    /// non-activating subclass. The window must already exist.
    pub fn attach(hwnd: Hwnd, tray: TrayHandle) -> Arc<FlyoutWindow> {
        style_flyout(hwnd);
        round_corners(hwnd);
        let flyout = Arc::new(FlyoutWindow {
            hwnd,
            tray,
            height: Mutex::new(320.0),
            visible: AtomicBool::new(false),
            passive: AtomicBool::new(true),
            fade_gen: Arc::new(AtomicU64::new(0)),
        });
        // The subclass data points at the value inside a deliberately leaked
        // `Arc`: Windows keeps the pointer until the HWND is gone, which is
        // later than any Rust field here. Leaking the strong count keeps the
        // value alive for exactly that long.
        let raw = Arc::into_raw(Arc::clone(&flyout)) as usize;
        unsafe {
            let _ = SetWindowSubclass(hwnd.raw(), Some(flyout_subclass), SUBCLASS_ID, raw);
        }
        flyout
    }

    pub fn hwnd(&self) -> Hwnd {
        self.hwnd
    }

    pub fn set_passive(&self, passive: bool) {
        self.passive.store(passive, Ordering::SeqCst);
    }

    pub fn is_passive(&self) -> bool {
        self.passive.load(Ordering::SeqCst)
    }

    fn scale_and_icon(
        &self,
    ) -> (
        Option<maxtokens_logic::flyout::Rect>,
        maxtokens_logic::flyout::Rect,
        f64,
    ) {
        let icon = tray::icon_rect(self.tray.tray_hwnd());
        let (x, y) = icon.map(|r| (r.center_x(), r.center_y())).unwrap_or((0, 0));
        let scale = scale_at(x, y);
        let work = work_area_at(x, y).unwrap_or(maxtokens_logic::flyout::Rect {
            x: 0,
            y: 0,
            w: (1920.0 * scale) as i32,
            h: (1040.0 * scale) as i32,
        });
        (icon, work, scale)
    }

    fn current_height(&self) -> f64 {
        *self.height.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_current_height(&self, height: f64) {
        *self.height.lock().unwrap_or_else(|e| e.into_inner()) = height;
    }

    /// The views measured themselves: clamp to the icon monitor's work area and
    /// resize (and re-place) the hidden or shown window.
    pub fn set_content_height(&self, requested: f64) {
        if !requested.is_finite() || requested <= 0.0 {
            return;
        }
        let (icon, work, scale) = self.scale_and_icon();
        let height = fit_height(requested, work.h, scale);
        if (height - self.current_height()).abs() <= 0.01 {
            return;
        }
        self.set_current_height(height);
        // A hidden panel only records the measurement; `show` sizes and places
        // it, so a hidden flyout never causes Win32 layout traffic.
        if !self.visible.load(Ordering::SeqCst) {
            return;
        }
        let (w, h) = physical((WIDTH, height), scale);
        let frame = frame_rect(self.hwnd);
        let (x, y) = place(icon, work, (w, h), frame.location(), GAP);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd.raw(),
                Some(HWND_TOPMOST),
                x,
                y,
                w + frame.left + frame.right,
                h + frame.top + frame.bottom,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    /// Shows the warm window over the icon, fading in from alpha 0. Showing it
    /// again while it is up only moves the foreground (no second fade).
    pub fn show(&self, focus: bool) {
        if self.visible.load(Ordering::SeqCst) {
            if focus {
                self.set_passive(false);
                activate(self.hwnd);
            }
            return;
        }
        let (icon, work, scale) = self.scale_and_icon();
        let height = fit_height(self.current_height(), work.h, scale);
        let (w, h) = physical((WIDTH, height), scale);
        // Move first so Windows applies the target monitor's DPI (and resizes
        // the frame), then measure that frame and set the exact client size and
        // position. This is the mixed-DPI sequence the old shell documented.
        let frame = frame_rect(self.hwnd);
        let (x, y) = place(icon, work, (w, h), frame.location(), GAP);
        crate::shell::move_window(self.hwnd, x, y);
        let frame = frame_rect(self.hwnd);
        let (x, y) = place(icon, work, (w, h), frame.location(), GAP);
        self.set_passive(!focus);
        let gen = self.fade_gen.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        add_layered(self.hwnd);
        set_alpha(self.hwnd, 0);
        place_window(self.hwnd, x, y, w, h, true, !focus);
        if focus {
            activate(self.hwnd);
        }
        self.visible.store(true, Ordering::SeqCst);
        fade_in(self.hwnd, Arc::clone(&self.fade_gen), gen);
    }

    pub fn hide(&self) {
        self.fade_gen.fetch_add(1, Ordering::SeqCst);
        if !self.visible.swap(false, Ordering::SeqCst) {
            return;
        }
        hide_window(self.hwnd);
        // The next show starts at alpha 0 again; keeping the layered style on
        // the hidden window avoids a style change on the show path.
        add_layered(self.hwnd);
        set_alpha(self.hwnd, 0);
    }

    /// Brings the window to the foreground and turns off passive mode (the
    /// user clicked inside: the flyout is pinned until dismissed).
    pub fn pin(&self) {
        self.set_passive(false);
        activate(self.hwnd);
    }

    /// The panel's outer rect as the watchdog should test it (the hidden frame
    /// included, which is the window to the hand).
    pub fn outer_rect(&self) -> Option<maxtokens_logic::flyout::Rect> {
        window_rect(self.hwnd)
    }
}

unsafe extern "system" fn flyout_subclass(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _id: usize,
    data: usize,
) -> windows::Win32::Foundation::LRESULT {
    // `data` points at the `FlyoutWindow` inside an `Arc` leaked in `attach`.
    let flyout = unsafe { &*(data as *const FlyoutWindow) };
    if message == WM_MOUSEACTIVATE && flyout.is_passive() {
        return windows::Win32::Foundation::LRESULT(MA_NOACTIVATE as isize);
    }
    // A click inside while passive is the click that pins it; let GPUI see it.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Fades `WS_EX_LAYERED` alpha 0 -> 255 in ~120 ms, then drops the layered
/// style so DWM/DirectComposition presents normally. Aborts immediately if a
/// hide or newer show advances `fade_gen`.
fn fade_in(hwnd: Hwnd, fade_gen: Arc<AtomicU64>, expected: u64) {
    std::thread::Builder::new()
        .name("maxtokens-flyout-fade".into())
        .spawn(move || {
            for step in 1..=8u16 {
                std::thread::sleep(Duration::from_millis(15));
                if fade_gen.load(Ordering::SeqCst) != expected {
                    return;
                }
                set_alpha(hwnd, (step * 255 / 8) as u8);
            }
            if fade_gen.load(Ordering::SeqCst) == expected {
                clear_layered(hwnd);
            }
        })
        .ok();
}

// Keep the removal API compiled: the app never destroys the flyout, but a
// future quit path should remove the subclass before the HWND dies.
#[allow(dead_code)]
pub fn detach(hwnd: Hwnd) {
    unsafe {
        let _ = RemoveWindowSubclass(hwnd.raw(), Some(flyout_subclass), SUBCLASS_ID);
    }
}
