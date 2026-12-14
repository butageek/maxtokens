//! The pre-warmed GPUI flyout window, performed on GPUI's UI thread (matching
//! `Ray-lea/Argus`'s `shell/flyout.rs` + `shell/main_wndproc.rs`).
//!
//! One `SetWindowSubclass` on GPUI's flyout HWND handles:
//! * `WM_MOUSEACTIVATE` -> `MA_NOACTIVATE` while passive (hover-opened);
//! * `TRAY_MESSAGE` -> tray hover, left-click toggle, right-click menu;
//! * `TaskbarCreated` -> recreate the tray icon when Explorer restarts;
//! * `WM_MAXTOKENS_OPEN` / `WM_MAXTOKENS_QUIT` -> single-instance handover.
//!
//! All mutating Win32 window calls (`place_and_show`, `hide`, `set_alpha`,
//! `activate`, `set_content_height`) run on GPUI's UI thread — never from the
//! background watchdog thread.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use maxtokens_logic::flyout::{
    fit_height, physical, place_anchored, scale_px, Anchor, GAP, MARGIN, WIDTH,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, WM_MOUSEACTIVATE,
    WM_NCDESTROY,
};

use crate::app::AppEvent;
use crate::shell::single_instance::{WM_MAXTOKENS_OPEN, WM_MAXTOKENS_QUIT};
use crate::shell::tray::{taskbar_created_message, TrayHandle, TRAY_MESSAGE};
use crate::shell::watchdog::WatchdogEvent;
use crate::shell::{
    activate, cursor_pos, diag, frame_rect, hide_window, move_window, overflow_window_rect,
    place_window, round_corners, scale_at, set_alpha, style_flyout, window_rect, work_area_at,
    Hwnd,
};

const SUBCLASS_ID: usize = 0x4d58_5453; // "MXTS"

/// Native state attached to GPUI's pre-warmed flyout HWND.
pub struct FlyoutWindow {
    hwnd: Hwnd,
    tray: TrayHandle,
    app_tx: async_channel::Sender<AppEvent>,
    watchdog_tx: Sender<WatchdogEvent>,
    /// Current client height in logical pixels (measured by `FlyoutView`).
    height: Mutex<f64>,
    /// The overflow popup rect latched when the flyout was shown (cleared
    /// on hide), so a resize keeps avoiding a popup that may have closed.
    active_overflow: Mutex<Option<maxtokens_logic::flyout::Rect>>,
    visible: AtomicBool,
    /// Hover-opened: `WM_MOUSEACTIVATE` must return `MA_NOACTIVATE`.
    passive: AtomicBool,
    /// Generation counter cancelling any in-flight UI-thread fade task.
    fade_gen: AtomicU64,
}

impl FlyoutWindow {
    /// Styles the freshly created hidden GPUI window and installs the subclass
    /// handling passive activation, tray callbacks, `TaskbarCreated`, and
    /// single-instance handover. Must be called on GPUI's UI thread.
    pub fn attach(
        hwnd: Hwnd,
        tray: TrayHandle,
        app_tx: async_channel::Sender<AppEvent>,
        watchdog_tx: Sender<WatchdogEvent>,
    ) -> Arc<FlyoutWindow> {
        style_flyout(hwnd);
        round_corners(hwnd);
        let flyout = Arc::new(FlyoutWindow {
            hwnd,
            tray,
            app_tx,
            watchdog_tx,
            height: Mutex::new(260.0),
            active_overflow: Mutex::new(None),
            visible: AtomicBool::new(false),
            passive: AtomicBool::new(true),
            fade_gen: AtomicU64::new(0),
        });
        let raw = Arc::into_raw(Arc::clone(&flyout)) as usize;
        unsafe {
            let _ = SetWindowSubclass(hwnd.raw(), Some(flyout_subclass), SUBCLASS_ID, raw);
        }
        diag(&format!("flyout::attach hwnd={:?}", hwnd.raw()));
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

    pub fn next_fade_gen(&self) -> u64 {
        self.fade_gen.fetch_add(1, Ordering::SeqCst).wrapping_add(1)
    }

    pub fn fade_gen(&self) -> u64 {
        self.fade_gen.load(Ordering::SeqCst)
    }

    fn scale_and_anchor(
        &self,
        refresh_overflow: bool,
    ) -> (Anchor, maxtokens_logic::flyout::Rect, f64) {
        let icon = self.tray.icon_rect();
        let cursor = cursor_pos();
        let (x, y) = icon
            .map(|r| (r.center_x(), r.center_y()))
            .unwrap_or((cursor.0.round() as i32, cursor.1.round() as i32));
        let scale = scale_at(x, y);
        let work = work_area_at(x, y).unwrap_or(maxtokens_logic::flyout::Rect {
            x: 0,
            y: 0,
            w: (1920.0 * scale) as i32,
            h: (1040.0 * scale) as i32,
        });
        let mut latched = self
            .active_overflow
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if refresh_overflow || latched.is_none() {
            *latched = overflow_window_rect(self.hwnd, icon, cursor, work);
        }
        let anchor = match *latched {
            Some(overflow) => Anchor::Overflow(overflow),
            None => match icon {
                Some(icon) => Anchor::TaskbarIcon(icon),
                None => Anchor::None,
            },
        };
        (anchor, work, scale)
    }

    fn current_height(&self) -> f64 {
        *self.height.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_current_height(&self, height: f64) {
        *self.height.lock().unwrap_or_else(|e| e.into_inner()) = height;
    }

    /// Called on GPUI's UI thread when `FlyoutView` measures its height.
    /// Returns `true` when the visible window was actually resized.
    pub fn set_content_height(&self, requested: f64) -> bool {
        if !requested.is_finite() || requested <= 0.0 {
            return false;
        }
        let (anchor, work, scale) = self.scale_and_anchor(false);
        let height = fit_height(requested, work.h, scale);
        if (height - self.current_height()).abs() <= 0.01 {
            return false;
        }
        self.set_current_height(height);
        if !self.visible.load(Ordering::SeqCst) {
            return false;
        }
        let (w, h) = physical((WIDTH, height), scale);
        let frame = frame_rect(self.hwnd);
        let (x, y) = place_anchored(
            anchor,
            work,
            (w, h),
            frame.location(),
            scale_px(GAP, scale),
            scale_px(MARGIN, scale),
        );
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
        true
    }

    /// Places and shows the warm flyout at alpha 0 on GPUI's UI thread.
    /// Returns `Some(fade_gen)` when a new fade-in should run, or `None` if
    /// already visible.
    pub fn show_transparent(&self, focus: bool) -> Option<u64> {
        if self.visible.load(Ordering::SeqCst) {
            if focus {
                self.set_passive(false);
                activate(self.hwnd);
            }
            return None;
        }
        let (anchor, work, scale) = self.scale_and_anchor(true);
        let height = fit_height(self.current_height(), work.h, scale);
        let (w, h) = physical((WIDTH, height), scale);
        let gap = scale_px(GAP, scale);
        let margin = scale_px(MARGIN, scale);
        // Mixed-DPI move first so Windows applies the target monitor's frame.
        let frame = frame_rect(self.hwnd);
        let (x, y) = place_anchored(anchor, work, (w, h), frame.location(), gap, margin);
        move_window(self.hwnd, x, y);
        let frame = frame_rect(self.hwnd);
        let (x, y) = place_anchored(anchor, work, (w, h), frame.location(), gap, margin);

        diag(&format!(
            "flyout::show focus={focus} anchor={anchor:?} work={work:?} scale={scale:.2} pos=({x},{y}) client=({w},{h})"
        ));

        self.set_passive(!focus);
        let gen = self.next_fade_gen();
        set_alpha(self.hwnd, Some(0));
        place_window(self.hwnd, x, y, w, h, true);
        self.visible.store(true, Ordering::SeqCst);
        Some(gen)
    }

    pub fn set_alpha(&self, alpha: Option<u8>) {
        set_alpha(self.hwnd, alpha);
    }

    pub fn activate(&self) {
        self.set_passive(false);
        activate(self.hwnd);
    }

    /// Hides the flyout on GPUI's UI thread.
    pub fn hide(&self) {
        self.next_fade_gen();
        *self
            .active_overflow
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        if !self.visible.swap(false, Ordering::SeqCst) {
            return;
        }
        diag("flyout::hide");
        set_alpha(self.hwnd, Some(0));
        hide_window(self.hwnd);
    }

    /// The panel's outer rect for the watchdog's cursor test (read-only).
    pub fn outer_rect(&self) -> Option<maxtokens_logic::flyout::Rect> {
        window_rect(self.hwnd)
    }
}

unsafe extern "system" fn flyout_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    let flyout = unsafe { &*(data as *const FlyoutWindow) };
    if message == WM_MOUSEACTIVATE && flyout.is_passive() {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if message == TRAY_MESSAGE {
        flyout.tray.handle_callback(hwnd, lparam);
        return LRESULT(0);
    }
    let taskbar_created = taskbar_created_message();
    if taskbar_created != 0 && message == taskbar_created {
        flyout.tray.recreate();
        return LRESULT(0);
    }
    if message == WM_MAXTOKENS_OPEN {
        diag("single-instance: received WM_MAXTOKENS_OPEN");
        let _ = flyout.watchdog_tx.send(WatchdogEvent::Open);
        return LRESULT(0);
    }
    if message == WM_MAXTOKENS_QUIT {
        diag("single-instance: received WM_MAXTOKENS_QUIT");
        let _ = flyout.app_tx.try_send(AppEvent::Quit);
        return LRESULT(0);
    }
    if message == WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(flyout_subclass), SUBCLASS_ID);
            let result = DefSubclassProc(hwnd, message, wparam, lparam);
            drop(Arc::from_raw(data as *const FlyoutWindow));
            return result;
        }
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}
