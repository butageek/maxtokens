//! MaxTokens: a pure-Rust GPUI tray app with a native Win32 tray icon and
//! flyout. This file is only the process entry point:
//!
//! * DPI awareness before any window exists (the manifest is the other half);
//! * the release-only single-instance guard — a plain second launch opens the
//!   running flyout, `maxtokens.exe --quit` asks it to remove its tray icon and
//!   exit (what `tools/install.ps1` / `uninstall.ps1` send);
//! * GPUI's application loop (`app::run`), which owns the tray threads and the
//!   update checker.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod views;

#[cfg(windows)]
fn main() {
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };

    // Before the first window: per-monitor v2. The embedded manifest asks for
    // the same; this call covers a build whose resources were not embedded.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let quit = std::env::args().skip(1).any(|arg| arg == "--quit");

    // Release builds only: a running installed MaxTokens must not swallow
    // `cargo run` in development (AGENTS.md "Clean stop of a tray app").
    // Keep the guard bound in `main`'s outer scope so the named mutex stays
    // held for the entire lifetime of `app::run()`.
    #[cfg(not(debug_assertions))]
    let _instance_guard = match shell::single_instance::claim(quit) {
        shell::single_instance::Startup::Primary(guard) => {
            if quit {
                return;
            }
            guard
        }
        shell::single_instance::Startup::HandedOff => return,
    };
    #[cfg(debug_assertions)]
    {
        // Debug builds start normally; the guard's code is still compiled and
        // linted by the release-profile CI job.
        let _ = quit;
    }

    if let Err(error) = app::run() {
        eprintln!("maxtokens: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "maxtokens is a Windows tray app (GPUI + native Win32); this build has no desktop shell."
    );
}
