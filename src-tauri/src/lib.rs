//! `maxtokens` — the MaxTokens tray app.
//!
//! * [`host`] — keys (environment, then the OS credential store) → scheduler,
//!   tooltip/menu text, one-off key tests (no Tauri types).
//! * [`update`] — the GitHub `releases/latest` check and the in-place upgrade
//!   through `tools/install.ps1` (pure parts unit-tested).
//! * [`commands`] — what the pages call (`get_usage`, `set_key`,
//!   `open_settings`, …).
//! * [`flyout`] — the tray flyout's rules (hover-open, leave-close, click
//!   toggle, focus) and its placement over the tray icon, unit-tested.
//! * `app` — the Tauri shell: tray, the flyout, the settings window, Rust →
//!   UI events, updater wiring.
//!
//! Dev: `npm run app:dev` from the repo root (after `npm ci` and `cd ui && npm ci`).
//! Linux hosts cannot build this crate (webkit2gtk); they run the rest of the
//! workspace and `cargo check --target x86_64-pc-windows-gnu -p maxtokens`.
//!
//! A release build is single-instance: launching it again (Start menu) opens
//! the flyout of the running instance, and `maxtokens.exe --quit` makes it
//! quit — that is how the installer stops a running MaxTokens cleanly.

pub mod commands;
pub mod flyout;
pub mod host;
pub mod update;

mod app;

/// Starts the tray app (blocks until Quit).
pub fn run() {
    app::run()
}
