//! `maxtokens` — the MaxTokens tray app.
//!
//! * [`host`] — keys → scheduler, tooltip/menu text (no Tauri types).
//! * [`update`] — the GitHub `releases/latest` check and the in-place upgrade
//!   through `tools/install.ps1` (pure parts unit-tested).
//! * `app` — the Tauri shell: tray, panel window, Rust → UI bridge, updater wiring.
//!
//! Dev: `npm run app:dev` from the repo root (after `npm ci` and `cd ui && npm ci`).
//! Linux hosts cannot build this crate (webkit2gtk); they run the rest of the
//! workspace and `cargo check --target x86_64-pc-windows-gnu -p maxtokens`.
//!
//! A release build is single-instance: launching it again (Start menu) opens
//! the panel of the running instance, and `maxtokens.exe --quit` makes it quit
//! — that is how the installer stops a running MaxTokens cleanly.

pub mod host;
pub mod update;

mod app;

/// Starts the tray app (blocks until Quit).
pub fn run() {
    app::run()
}
