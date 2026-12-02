//! `maxtokens` — the MaxTokens tray app.
//!
//! * [`host`] — config + keys → scheduler, tooltip/menu text (no Tauri types).
//! * `app` — the Tauri shell: tray, panel window, Rust → UI bridge.
//!
//! Dev: `npm run app:dev` from the repo root (after `npm ci` and `cd ui && npm ci`).
//! Linux hosts cannot build this crate (webkit2gtk); they run the rest of the
//! workspace and `cargo check --target x86_64-pc-windows-gnu -p maxtokens`.

pub mod host;

mod app;

/// Starts the tray app (blocks until Quit).
pub fn run() {
    app::run()
}
