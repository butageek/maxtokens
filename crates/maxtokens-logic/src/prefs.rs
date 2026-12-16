//! The app's display preferences, persisted beside the executable's data in
//! `%APPDATA%\MaxTokens\settings.json` (Windows) — no Chromium LevelDB, no
//! WebView2 `localStorage`.
//!
//! The defaults are deliberate: follow the system theme, the detailed flyout
//! layout and the "left" quota metric. A missing or damaged file is not an
//! error: the app starts with the defaults and rewrites the file on the next
//! change. Writes go through a uniquely named temporary file in the same
//! directory and `fs::rename` over the target, so a crash mid-write cannot
//! leave a half-written `settings.json` behind (`rename` replaces the
//! destination atomically on Windows and Unix).
//!
//! The schema is plain camel-free serde: `theme`, `layout`, `metric`,
//! `settings_bounds`, `login_paths` (manual local-CLI login locations keyed
//! by provider id). All fields are optional when reading, so a file written
//! by an older version keeps working.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::flyout::Rect;

/// Default and minimum logical dimensions for the Settings window.
pub const SETTINGS_DEFAULT: (f64, f64) = (620.0, 580.0);
pub const SETTINGS_MIN: (f64, f64) = (500.0, 460.0);

/// Directory under `%APPDATA%`.
pub const APP_DIR: &str = "MaxTokens";
/// File inside [`APP_DIR`].
pub const FILE_NAME: &str = "settings.json";

/// Which theme to use: follow Windows, or force light/dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the Windows app theme.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
}

/// Flyout layout: every window of every provider, or one tight summary row
/// per provider with a drill-in detail view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Detailed,
    Compact,
}

impl Layout {
    pub fn as_str(self) -> &'static str {
        match self {
            Layout::Detailed => "detailed",
            Layout::Compact => "compact",
        }
    }
}

/// Whether the big percentage and the bars show what is left or what was used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Metric {
    #[default]
    Left,
    Used,
}

impl Metric {
    pub fn as_str(self) -> &'static str {
        match self {
            Metric::Left => "left",
            Metric::Used => "used",
        }
    }
}

/// The settings window's last position and size, in logical (scale-independent)
/// pixels. `None` until the window has been opened once; then the shell centres
/// it instead of restoring.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Resolves the Settings window's client bounds in logical screen coordinates
/// against a monitor's work area (`work`, physical px) and DPI `scale`.
///
/// * If `saved` is valid and lies entirely inside the logical work area, it is
///   restored as-is.
/// * Otherwise (first open, disconnected monitor, or bounds clipped/pushed off
///   the work area), the window is centered cleanly inside the work area.
pub fn resolve_settings_bounds(saved: Option<Bounds>, work: Rect, scale: f64) -> Bounds {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let work_x = f64::from(work.x) / scale;
    let work_y = f64::from(work.y) / scale;
    let work_w = (f64::from(work.w) / scale).max(SETTINGS_MIN.0);
    let work_h = (f64::from(work.h) / scale).max(SETTINGS_MIN.1);

    if let Some(b) = saved {
        let valid = b.x.is_finite()
            && b.y.is_finite()
            && b.width.is_finite()
            && b.height.is_finite()
            && b.width >= SETTINGS_MIN.0
            && b.height >= SETTINGS_MIN.1
            && b.width <= work_w
            && b.height <= work_h;
        let inside = b.x >= work_x
            && b.y >= work_y
            && b.x + b.width <= work_x + work_w
            && b.y + b.height <= work_y + work_h;
        if valid && inside {
            return b;
        }
    }

    let width = saved
        .filter(|b| b.width.is_finite() && b.width >= SETTINGS_MIN.0)
        .map_or(SETTINGS_DEFAULT.0, |b| b.width)
        .min(work_w);
    let height = saved
        .filter(|b| b.height.is_finite() && b.height >= SETTINGS_MIN.1)
        .map_or(SETTINGS_DEFAULT.1, |b| b.height)
        .min(work_h);
    Bounds {
        x: (work_x + (work_w - width) / 2.0).round(),
        y: (work_y + (work_h - height) / 2.0).round(),
        width: width.round(),
        height: height.round(),
    }
}

/// Everything persisted in `settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Theme,
    pub layout: Layout,
    pub metric: Metric,
    /// The settings window's last geometry, if it has been shown and moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings_bounds: Option<Bounds>,
    /// Manual local-CLI login locations, keyed by provider id (`codex` → a
    /// folder or UNC path); blank entries are removed. Absent means default
    /// discovery (`CODEX_HOME`, then `~/.codex`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub login_paths: BTreeMap<String, String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            layout: Layout::Detailed,
            metric: Metric::Left,
            settings_bounds: None,
            login_paths: BTreeMap::new(),
        }
    }
}

impl Prefs {
    /// The manual login location for `provider`, trimmed; `None` when unset
    /// or blank.
    pub fn login_path(&self, provider: &str) -> Option<PathBuf> {
        self.login_paths
            .get(provider)
            .map(|path| path.trim())
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    }

    /// Sets (or clears, when blank) the manual login location for `provider`.
    pub fn set_login_path(&mut self, provider: &str, path: Option<&str>) {
        match path.map(str::trim).filter(|path| !path.is_empty()) {
            Some(path) => {
                self.login_paths
                    .insert(provider.to_string(), path.to_string());
            }
            None => {
                self.login_paths.remove(provider);
            }
        }
    }

    /// `%APPDATA%\MaxTokens\settings.json` (with `$HOME/.config` as the
    /// non-Windows fallback so a Linux smoke build never panics). `None` when
    /// neither variable is set.
    pub fn path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|home| PathBuf::from(home).join(".config"))
            })?;
        Some(base.join(APP_DIR).join(FILE_NAME))
    }

    /// Reads the file at [`Prefs::path`], falling back to the defaults.
    pub fn load() -> Prefs {
        match Prefs::path() {
            Some(path) => Prefs::load_from(&path),
            None => Prefs::default(),
        }
    }

    /// Reads `path`; a missing, unreadable or malformed file is the default
    /// preference set (and is reported on stderr, never fatal).
    pub fn load_from(path: &Path) -> Prefs {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Prefs::default(),
            Err(e) => {
                eprintln!("maxtokens: cannot read {}: {e}", path.display());
                return Prefs::default();
            }
        };
        match serde_json::from_slice::<Prefs>(&bytes) {
            Ok(prefs) => prefs,
            Err(e) => {
                eprintln!(
                    "maxtokens: ignoring malformed {} ({e}); using defaults",
                    path.display()
                );
                Prefs::default()
            }
        }
    }

    /// Saves to [`Prefs::path`] when there is one; returns whether it did.
    pub fn save(&self) -> io::Result<bool> {
        match Prefs::path() {
            Some(path) => self.save_to(&path).map(|()| true),
            None => Ok(false),
        }
    }

    /// Atomically writes `path`: a unique temp file in the same directory,
    /// flushed and synced, then renamed over the destination. Any failure
    /// removes the temp file and leaves the previous `settings.json` alone.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = match path.parent() {
            Some(parent) => parent.join(format!(
                ".{FILE_NAME}.{}.{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )),
            None => PathBuf::from(format!(
                ".{FILE_NAME}.{}.{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )),
        };
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&json)?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "maxtokens-prefs-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_are_system_detailed_and_left() {
        let p = Prefs::default();
        assert_eq!(p.theme, Theme::System);
        assert_eq!(p.layout, Layout::Detailed);
        assert_eq!(p.metric, Metric::Left);
        assert!(p.settings_bounds.is_none());
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(
            json,
            r#"{"theme":"system","layout":"detailed","metric":"left"}"#
        );
    }

    #[test]
    fn login_paths_trim_clear_and_round_trip() {
        let dir = temp_dir("login-paths");
        let path = dir.join("settings.json");
        let mut prefs = Prefs::default();
        prefs.set_login_path("codex", Some("  /custom/codex  "));
        assert_eq!(
            prefs.login_path("codex"),
            Some(PathBuf::from("/custom/codex"))
        );
        assert_eq!(prefs.login_path("other"), None);
        prefs.save_to(&path).unwrap();
        let loaded = Prefs::load_from(&path);
        assert_eq!(
            loaded.login_path("codex"),
            Some(PathBuf::from("/custom/codex"))
        );

        prefs.set_login_path("codex", Some("   "));
        assert_eq!(prefs.login_path("codex"), None);
        assert!(!serde_json::to_string(&prefs)
            .unwrap()
            .contains("login_paths"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_the_default_and_not_an_error() {
        let dir = temp_dir("missing");
        assert_eq!(Prefs::load_from(&dir.join("none.json")), Prefs::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_malformed_file_falls_back_to_the_defaults() {
        let dir = temp_dir("malformed");
        let path = dir.join("settings.json");
        fs::write(&path, b"{not json").unwrap();
        assert_eq!(Prefs::load_from(&path), Prefs::default());
        // A partial document keeps the values it does have and defaults the rest.
        fs::write(&path, br#"{"theme":"dark"}"#).unwrap();
        let p = Prefs::load_from(&path);
        assert_eq!(p.theme, Theme::Dark);
        assert_eq!(p.layout, Layout::Detailed);
        assert_eq!(p.metric, Metric::Left);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn round_trips_every_field_through_an_atomic_write() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("settings.json");
        let mut prefs = Prefs {
            theme: Theme::Dark,
            layout: Layout::Compact,
            metric: Metric::Used,
            settings_bounds: Some(Bounds {
                x: 120.0,
                y: 80.0,
                width: 620.0,
                height: 580.0,
            }),
            login_paths: BTreeMap::new(),
        };
        prefs.set_login_path("codex", Some("/custom/codex"));
        prefs.save_to(&path).unwrap();
        assert_eq!(Prefs::load_from(&path), prefs);
        // No temp file survives a successful write, and a second write replaces
        // the first in place.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let mut changed = prefs.clone();
        changed.theme = Theme::Light;
        changed.save_to(&path).unwrap();
        assert_eq!(Prefs::load_from(&path).theme, Theme::Light);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unknown_fields_are_ignored_and_strings_are_case_sensitive() {
        let dir = temp_dir("unknown");
        let path = dir.join("settings.json");
        fs::write(
            &path,
            br#"{"theme":"light","layout":"compact","metric":"used","future":true}"#,
        )
        .unwrap();
        let p = Prefs::load_from(&path);
        assert_eq!(
            (p.theme, p.layout, p.metric),
            (Theme::Light, Layout::Compact, Metric::Used)
        );
        fs::write(&path, br#"{"theme":"DARK"}"#).unwrap();
        assert_eq!(Prefs::load_from(&path), Prefs::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_path_ends_with_the_documented_name() {
        if let Some(path) = Prefs::path() {
            assert!(path.ends_with(Path::new(APP_DIR).join(FILE_NAME)));
        }
    }

    #[test]
    fn settings_bounds_center_when_missing_or_clipped_and_preserve_when_inside() {
        // 4K monitor at 150% with a 72 px (48 logical px) top taskbar.
        let work = Rect {
            x: 0,
            y: 72,
            w: 3840,
            h: 2088,
        };
        // First open: centered inside logical work area (0, 48, 2560x1392).
        assert_eq!(
            resolve_settings_bounds(None, work, 1.5),
            Bounds {
                x: 970.0,
                y: 454.0,
                width: 620.0,
                height: 580.0,
            }
        );
        // Valid saved position inside the work area is preserved verbatim.
        let inside = Bounds {
            x: 320.0,
            y: 180.0,
            width: 640.0,
            height: 600.0,
        };
        assert_eq!(resolve_settings_bounds(Some(inside), work, 1.5), inside);
        // Corrupted/drifted bounds clipped past the bottom are re-centered.
        let clipped_bottom = Bounds {
            x: 970.0,
            y: 854.0,
            width: 785.33,
            height: 684.0,
        };
        assert_eq!(
            resolve_settings_bounds(Some(clipped_bottom), work, 1.5),
            Bounds {
                x: 887.0,
                y: 402.0,
                width: 785.0,
                height: 684.0,
            }
        );
        // Bounds under a top taskbar (y < 48) are re-centered.
        let under_top_bar = Bounds {
            x: 400.0,
            y: 10.0,
            width: 620.0,
            height: 580.0,
        };
        assert_eq!(
            resolve_settings_bounds(Some(under_top_bar), work, 1.5),
            Bounds {
                x: 970.0,
                y: 454.0,
                width: 620.0,
                height: 580.0,
            }
        );
        // Oversized saved window is clamped to the work area and centered.
        let small_work = Rect {
            x: 0,
            y: 0,
            w: 800,
            h: 600,
        };
        let huge = Bounds {
            x: 100.0,
            y: 100.0,
            width: 1200.0,
            height: 900.0,
        };
        assert_eq!(
            resolve_settings_bounds(Some(huge), small_work, 1.0),
            Bounds {
                x: 0.0,
                y: 0.0,
                width: 800.0,
                height: 600.0,
            }
        );
    }
}
