//! MaxTokens' Tauri-free application logic.
//!
//! Everything below a desktop shell lives here, so it is unit-tested on every
//! host that can build the workspace (including Linux/WSL) and shared unchanged
//! between the GPUI app and the tests:
//!
//! | Module | What it owns |
//! |---|---|
//! | [`host`] | keys → polling jobs → scheduler, plus the tray tooltip/menu strings |
//! | [`login`] | Windows/WSL auto-detection of local-CLI login locations |
//! | [`flyout`] | the flyout state machine, placement maths and the watchdog's gate |
//! | [`prefs`] | `%APPDATA%\MaxTokens\settings.json` (theme, layout, metric, window bounds) |
//! | [`format`] | the React UI's formatting helpers (countdowns, percentages, freshness, errors) |
//! | [`update`] | the GitHub release check and the in-place installer command |
//!
//! Nothing here depends on GPUI, Win32, Tauri or a network being up. The
//! desktop shell (`src-gpui`) performs the actions these modules decide on.

pub mod flyout;
pub mod format;
pub mod host;
pub mod login;
pub mod prefs;
pub mod update;
