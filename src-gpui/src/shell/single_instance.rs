//! Release-only single-instance guard.
//!
//! A tray app has no main window for `CloseMainWindow` to reach, and a
//! force-killed one leaves a ghost tray icon. So release builds take a named
//! mutex (`Local\MaxTokens.SingleInstance.v1`): a second launch finds the
//! running instance's GPUI flyout window (titled `"MaxTokens"`) and posts it
//! `WM_MAXTOKENS_OPEN` (Start menu → show the flyout) or `WM_MAXTOKENS_QUIT`
//! (`maxtokens.exe --quit`, which is how `tools/install.ps1` and
//! `tools/uninstall.ps1` stop the app before replacing/removing the exe) and
//! exits. Debug builds skip the guard so a running installed MaxTokens never
//! swallows `cargo run`.

use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_ALREADY_EXISTS, HANDLE, WIN32_ERROR,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};

/// Window title of the pre-warmed flyout HWND (Settings uses `"MaxTokens settings"`).
pub const FLYOUT_TITLE: &str = "MaxTokens";

/// Message: plain second launch — open/focus the flyout.
pub const WM_MAXTOKENS_OPEN: u32 = WM_APP + 0x41;
/// Message: `maxtokens.exe --quit` — remove the tray icon and exit cleanly.
pub const WM_MAXTOKENS_QUIT: u32 = WM_APP + 0x42;

/// The process-wide guard; dropping it releases the mutex name.
pub struct SingleInstance {
    handle: HANDLE,
}

unsafe impl Send for SingleInstance {}
unsafe impl Sync for SingleInstance {}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

/// Which instance this process is.
pub enum Startup {
    /// This process owns the name and should start the shell.
    Primary(SingleInstance),
    /// Another instance is running and was asked to open or quit.
    HandedOff,
}

/// Takes the named mutex. If another process owns it, hands `quit`/open to its
/// window and returns [`Startup::HandedOff`]. If the window is not there yet
/// (the other instance is still starting), retries for a few seconds.
pub fn claim(quit: bool) -> Startup {
    unsafe { SetLastError(WIN32_ERROR(0)) };
    let handle = unsafe { CreateMutexW(None, false, w!("Local\\MaxTokens.SingleInstance.v1")) };
    let handle = match handle {
        Ok(handle) => handle,
        Err(_) => {
            // A mutex failure must not keep the app from starting.
            return Startup::Primary(SingleInstance {
                handle: HANDLE::default(),
            });
        }
    };
    if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return Startup::Primary(SingleInstance { handle });
    }
    unsafe {
        let _ = CloseHandle(handle);
    }
    let message = if quit {
        WM_MAXTOKENS_QUIT
    } else {
        WM_MAXTOKENS_OPEN
    };
    for _ in 0..30 {
        if hand_off(message) {
            return Startup::HandedOff;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    crate::shell::diag(
        "another instance holds the single-instance mutex but its window never appeared; exiting",
    );
    Startup::HandedOff
}

fn hand_off(message: u32) -> bool {
    unsafe {
        let title = windows::core::HSTRING::from(FLYOUT_TITLE);
        let hwnd = FindWindowW(None, &title).ok();
        match hwnd {
            Some(hwnd) if !hwnd.is_invalid() => {
                PostMessageW(Some(hwnd), message, Default::default(), Default::default()).is_ok()
            }
            _ => false,
        }
    }
}
