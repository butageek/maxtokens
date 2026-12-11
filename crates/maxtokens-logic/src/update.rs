//! In-app update check and the in-place upgrade against the project's GitHub
//! releases (AGENTS.md "Distribution & updates").
//!
//! MaxTokens ships as a zip on GitHub Releases, so "is there a newer version"
//! is a `releases/latest` lookup compared with `CARGO_PKG_VERSION`. The check
//! is best-effort: every failure degrades to "no update known" and never
//! blocks startup. It runs once after startup ([`CHECK_UPDATES`]) and whenever
//! the tray's "Check for updates" is clicked.
//!
//! Applying an update reuses the official `tools/install.ps1` (the README
//! one-liner) instead of an HTTP/zip dependency tree: the tray item spawns
//! PowerShell, which downloads and runs the installer; the installer stops
//! this process at its replace step (`--quit`, see the script) and relaunches
//! it. If the installer exits while this process is still alive, it gave up
//! before that point and the tray item says so and points at `update.log`.
//!
//! Same pattern as linkport's `update.rs` (MIT, same author). Everything that
//! can be is pure and unit-tested: the version compare, the tag parsing, the
//! menu strings and the installer command.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use usage_core::http::{self, UreqHttp};

/// `owner/repo` of the public repository.
pub const REPO: &str = "butageek/maxtokens";
/// The running version (`[workspace.package] version`).
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Check for a newer release after startup (the tray and the settings page
/// can check again at any time).
pub const CHECK_UPDATES: bool = true;
/// Lets the app settle (and the first readings land) before the first check.
pub const STARTUP_DELAY: Duration = Duration::from_secs(3);
/// The releases page, opened from the tray's "Releases page" item and the settings page's link.
pub const RELEASES_URL: &str = "https://github.com/butageek/maxtokens/releases/latest";

const LATEST_URL: &str = "https://api.github.com/repos/butageek/maxtokens/releases/latest";
const INSTALLER_URL: &str =
    "https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1";
/// `update.log` lives next to the exe: `%LOCALAPPDATA%\MaxTokens`.
const INSTALL_DIR: &str = "MaxTokens";

/// Where the updater stands. One check and one install at a time; every
/// terminal state is reachable from the tray menu again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    /// No check has run yet (or checks are off).
    #[default]
    Unknown,
    Checking,
    /// The newest release is the running version (or older: a dev build).
    UpToDate,
    /// A newer release exists: its version, `v` stripped.
    Available(String),
    /// The check failed: why (offline, rate-limited, a tag that is not a version).
    Failed(String),
    /// The installer is running; this process expects to be stopped by it.
    Installing(String),
    /// The installer exited while this process is still alive: it gave up
    /// before the replace step (download failed, …). See `update.log`.
    InstallFailed(String),
}

impl State {
    /// The version waiting to be installed, if any.
    fn pending(&self) -> Option<&str> {
        match self {
            State::Available(v) | State::Installing(v) | State::InstallFailed(v) => Some(v),
            _ => None,
        }
    }
}

/// The updater's state, shared between the tray (reads) and the background
/// threads that run checks and installs (write). `revision` moves on every
/// change so the UI thread can tell when the menu needs rebuilding.
#[derive(Debug, Default)]
pub struct Updater {
    state: Mutex<State>,
    revision: AtomicU64,
}

impl Updater {
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    pub fn set(&self, state: State) {
        *self.state.lock().unwrap() = state;
        self.revision.fetch_add(1, Ordering::SeqCst);
    }
}

// ------------------------------------------------------------- checking ----

/// One check, on a background thread: `Checking`, then the outcome.
pub fn check_in_background(updater: &Arc<Updater>) {
    updater.set(State::Checking);
    let updater = Arc::clone(updater);
    std::thread::Builder::new()
        .name("maxtokens-update-check".into())
        .spawn(move || updater.set(check()))
        .expect("spawning the update check thread");
}

/// Asks GitHub for the newest published release tag (blocking, network-bound)
/// and classifies it against [`CURRENT`]. Never fails: a problem is a
/// [`State::Failed`] with the reason.
pub fn check() -> State {
    let http = match UreqHttp::new() {
        Ok(http) => http,
        Err(e) => return State::Failed(e.to_string()),
    };
    let tag = http::get_text(&http, LATEST_URL, "application/vnd.github+json")
        .map_err(|e| e.to_string())
        .and_then(|body| latest_tag(&body));
    match tag {
        Ok(tag) => classify(&tag, CURRENT),
        Err(e) => State::Failed(e),
    }
}

/// `tag_name` of a `releases/latest` document: `v0.1.1`.
pub fn latest_tag(body: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("unexpected response: {e}"))?;
    value
        .get("tag_name")
        .and_then(|t| t.as_str())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "no tag_name in the release document".to_string())
}

/// What a release tag means for the running version.
pub fn classify(latest_tag: &str, current: &str) -> State {
    let latest = strip_v(latest_tag).to_string();
    match parse_version(&latest) {
        Some(_) if is_newer(&latest, current) => State::Available(latest),
        Some(_) => State::UpToDate,
        None => State::Failed(format!("tag {latest_tag:?} is not a version")),
    }
}
pub fn strip_v(version: &str) -> &str {
    version.trim().trim_start_matches(['v', 'V'])
}

/// `1.2.3` → `(1, 2, 3)`. Exactly three numeric parts; garbage, a missing
/// part or a prerelease suffix is `None`, so a bad tag can never be
/// *installed*.
pub fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let numbers: Vec<&str> = version.trim().split('.').collect();
    if numbers.len() != 3 {
        return None;
    }
    Some((
        numbers[0].parse().ok()?,
        numbers[1].parse().ok()?,
        numbers[2].parse().ok()?,
    ))
}

/// Numeric `major.minor.patch` comparison; a `v` prefix on either side is
/// ignored, and anything unparseable is "not newer".
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (
        parse_version(strip_v(latest)),
        parse_version(strip_v(current)),
    ) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

// ------------------------------------------------------------ installing ---

/// Kick off the in-place upgrade: spawn the official installer, which stops
/// this process at its replace step and relaunches it — this process is
/// expected to disappear before the installer exits. If the installer exits
/// while we are still alive, it gave up before that point (download failed,
/// …): the state becomes [`State::InstallFailed`] and the tray points at the
/// log. Only the spawn happens on the caller's thread; the wait runs on its own.
pub fn install_in_background(updater: &Arc<Updater>) -> Result<(), String> {
    let version = match updater.state() {
        State::Available(v) | State::InstallFailed(v) => v,
        State::Installing(_) => return Err("an update is already being installed".into()),
        _ => return Err("no update is available".into()),
    };
    updater.set(State::Installing(version.clone()));
    let waited_version = version.clone();
    let (log, mut child) = match spawn_installer(&version) {
        Ok(spawned) => spawned,
        Err(e) => return install_failed(updater, &version, &update_log_path(), e),
    };
    let thread_updater = Arc::clone(updater);
    let thread_log = log.clone();
    let waited = std::thread::Builder::new()
        .name("maxtokens-update-install".into())
        .spawn(move || {
            let status = child.wait();
            eprintln!(
                "maxtokens: update installer exited early ({status:?}) — see {}",
                thread_log.display()
            );
            // Still alive: the installer never reached its replace step.
            thread_updater.set(State::InstallFailed(waited_version));
        });
    if let Err(e) = waited {
        return install_failed(
            updater,
            &version,
            &log,
            format!("cannot wait for the update installer: {e}"),
        );
    }
    Ok(())
}

/// An install attempt that did not get off the ground (the installer could
/// not be spawned, nobody could wait for it): the reason goes into
/// `update.log` — the tray's status line points there — and the state says the
/// install did not complete, so the click is answered in the menu instead of
/// only on stderr.
fn install_failed(
    updater: &Updater,
    version: &str,
    log: &Path,
    reason: String,
) -> Result<(), String> {
    eprintln!("maxtokens: {reason} — see {}", log.display());
    if let Some(parent) = log.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut out) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        use std::io::Write;
        let _ = writeln!(
            out,
            "=== MaxTokens {CURRENT}: update to v{version} did not start — {reason} ==="
        );
    }
    updater.set(State::InstallFailed(version.to_string()));
    Err(reason)
}

/// The PowerShell handed to `-Command`: download the official installer to a
/// unique temp file and run it as a file, removing the file afterwards.
/// Download-then-run-as-file rather than the README's `irm … | iex`, because
/// `iex` cannot run a script with a `param()` block under Windows PowerShell
/// 5.1 — the fallback when `pwsh` is missing. `-UseBasicParsing` keeps that
/// 5.1 fallback away from its Internet Explorer DOM parser (Server Core).
pub fn installer_script() -> String {
    [
        "$ErrorActionPreference = 'Stop'",
        "$p = Join-Path (Resolve-Path -LiteralPath $env:TEMP).Path ('maxtokens-install-' + [guid]::NewGuid().ToString('N') + '.ps1')",
        &format!(
            "try {{ irm {INSTALLER_URL} -UseBasicParsing -OutFile $p; & $p }} \
             finally {{ try {{ Remove-Item -LiteralPath $p -ErrorAction SilentlyContinue }} catch {{ }} }}"
        ),
    ]
    .join("; ")
}

/// `pwsh -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command <script>`
/// — the README one-liner, hidden, non-interactive. Test the shape here;
/// the shell itself is resolved per platform in [`shell`].
pub fn installer_args() -> Vec<String> {
    vec![
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-Command".into(),
        installer_script(),
    ]
}

/// Where the installer's transcript goes: `%LOCALAPPDATA%\MaxTokens\update.log`
/// (next to the exe; the uninstaller removes it).
pub fn update_log_path() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(INSTALL_DIR)
        .join("update.log")
}

/// PowerShell 7 if it is on `PATH` (or in its default install location — the
/// installer may have just added it and this process' environment predates
/// that), else Windows PowerShell 5.1, which every Windows machine has.
/// Always an absolute path when one is known: a bare name would let a planted
/// `pwsh.exe` in the working directory hijack the call.
#[cfg(windows)]
fn shell() -> PathBuf {
    fn on_path(name: &str) -> Option<PathBuf> {
        let paths = std::env::var_os("PATH")?;
        std::env::split_paths(&paths)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    }
    fn in_dir(dir: Option<std::ffi::OsString>, rest: &[&str]) -> Option<PathBuf> {
        let mut path = PathBuf::from(dir?);
        path.extend(rest);
        path.is_file().then_some(path)
    }
    on_path("pwsh.exe")
        .or_else(|| {
            in_dir(
                std::env::var_os("ProgramFiles"),
                &["PowerShell", "7", "pwsh.exe"],
            )
        })
        .or_else(|| {
            in_dir(
                std::env::var_os("SystemRoot"),
                &["System32", "WindowsPowerShell", "v1.0", "powershell.exe"],
            )
        })
        .unwrap_or_else(|| PathBuf::from("powershell.exe"))
}

/// Spawn the installer hidden, with its output appended to `update.log` — a
/// file, not a pipe: this process is gone by the time the installer finishes,
/// and a broken pipe under `ErrorActionPreference = Stop` could abort the
/// install. Returns the log and the child (the caller waits on it).
#[cfg(windows)]
fn spawn_installer(version: &str) -> Result<(PathBuf, std::process::Child), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let log = update_log_path();
    let spawn = (|| -> std::io::Result<std::process::Child> {
        if let Some(parent) = log.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)?;
        use std::io::Write;
        writeln!(
            out,
            "=== MaxTokens {CURRENT}: installing v{version} — {} ===",
            chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC")
        )?;
        let err = out.try_clone()?;
        std::process::Command::new(shell())
            .args(installer_args())
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err))
            .spawn()
    })();
    spawn
        .map(|child| (log, child))
        .map_err(|e| format!("cannot start the update installer: {e}"))
}

#[cfg(not(windows))]
fn spawn_installer(_version: &str) -> Result<(PathBuf, std::process::Child), String> {
    Err("in-place updates are installed by tools/install.ps1 on Windows".into())
}

// ------------------------------------------------------------- menu text ---

/// The "Install update" item while a version is pending — `(text, enabled)` —
/// or `None` when there is nothing to install.
pub fn install_item(state: &State) -> Option<(String, bool)> {
    let version = state.pending()?;
    Some(match state {
        State::Installing(_) => (format!("Installing v{version}…"), false),
        _ => (format!("Install update v{version}"), true),
    })
}

/// The one-line status under the update items, when there is something to say.
pub fn status_line(state: &State) -> Option<String> {
    Some(match state {
        State::Unknown => return None,
        State::Checking => "Checking for updates…".into(),
        State::UpToDate => format!("Up to date (v{CURRENT})"),
        State::Available(v) => format!("v{v} available (running v{CURRENT})"),
        State::Failed(why) => format!("Update check failed: {why}"),
        State::Installing(v) => {
            format!("Installing v{v} — MaxTokens restarts when it is done")
        }
        State::InstallFailed(_) => {
            format!("Update did not complete — see update.log in %LOCALAPPDATA%\\{INSTALL_DIR}")
        }
    })
}

// ------------------------------------------------------------- UI view ----

/// What the settings page shows about updates — [`State`] flattened for
/// TypeScript: a `state` discriminator plus the strings the tray uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateView {
    /// `unknown`, `checking`, `up_to_date`, `available`, `failed`, `installing`,
    /// `install_failed`.
    pub state: &'static str,
    /// The version one can install (or tried to), `v` stripped.
    pub version: Option<String>,
    pub current: &'static str,
    /// The tray's status line, when there is something to say.
    pub status: Option<String>,
    /// Label of the install button (`None`: nothing to install) and whether
    /// it can be clicked.
    pub install: Option<(String, bool)>,
}

pub fn view(state: &State) -> UpdateView {
    let key = match state {
        State::Unknown => "unknown",
        State::Checking => "checking",
        State::UpToDate => "up_to_date",
        State::Available(_) => "available",
        State::Failed(_) => "failed",
        State::Installing(_) => "installing",
        State::InstallFailed(_) => "install_failed",
    };
    UpdateView {
        state: key,
        version: state.pending().map(str::to_string),
        current: CURRENT,
        status: status_line(state),
        install: install_item(state),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_versions_are_detected_numerically() {
        assert!(is_newer("v0.5.0", "0.4.9"));
        assert!(is_newer("0.4.2", "v0.4.1"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.10.0", "v0.9.0")); // numeric, not lexicographic
        assert!(is_newer("0.2.10", "0.2.9"));
    }

    #[test]
    fn same_older_and_unparseable_are_not_newer() {
        assert!(!is_newer("v0.4.0", "0.4.0"));
        assert!(!is_newer("v0.3.9", "0.4.0"));
        assert!(!is_newer("garbage", "0.4.0"));
        assert!(!is_newer("v0.5.0-beta", "0.4.0")); // prerelease: never nag
        assert!(!is_newer("", "0.4.0"));
        assert!(!is_newer("0.5", "0.4.9")); // missing part: never install a guess
        assert!(!is_newer("0.5.0", "0.4")); // nor upgrade onto an unknown current
        assert!(!is_newer("0.5.0.1", "0.4.0"));
        assert!(!is_newer("-1.0.0", "0.4.0"));
    }

    #[test]
    fn parses_and_strips_versions() {
        assert_eq!(strip_v("v0.3.0"), "0.3.0");
        assert_eq!(strip_v(" V1.2.3 "), "1.2.3");
        assert_eq!(strip_v("0.3.0"), "0.3.0");
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(
            parse_version("v1.2.3"),
            None,
            "the v is stripped before parsing"
        );
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("a.b.c"), None);
        assert_eq!(parse_version("1.2.3-rc1"), None);
    }

    #[test]
    fn reads_the_tag_name_leniently_but_not_from_garbage() {
        assert_eq!(
            latest_tag(r#"{"tag_name":"v0.1.1","name":"…","assets":[]}"#).unwrap(),
            "v0.1.1"
        );
        assert_eq!(latest_tag(r#"{"tag_name": " v0.2.0 "}"#).unwrap(), "v0.2.0");
        assert!(latest_tag(r#"{"tag_name":"  "}"#).is_err(), "blank tag");
        assert!(latest_tag(r#"{"message":"rate limit"}"#).is_err(), "no tag");
        assert!(latest_tag("<html>404</html>").is_err(), "not JSON");
        assert!(latest_tag("").is_err());
    }

    #[test]
    fn classifies_a_tag_against_the_running_version() {
        assert_eq!(
            classify("v0.1.1", "0.1.0"),
            State::Available("0.1.1".into())
        );
        assert_eq!(classify("0.1.0", "0.1.0"), State::UpToDate);
        assert_eq!(
            classify("v0.0.9", "0.1.0"),
            State::UpToDate,
            "older than a dev build"
        );
        assert_eq!(
            classify("nightly", "0.1.0"),
            State::Failed(r#"tag "nightly" is not a version"#.into())
        );
        assert_eq!(
            classify("v0.2.0-rc1", "0.1.0"),
            State::Failed(r#"tag "v0.2.0-rc1" is not a version"#.into())
        );
        // The real current version is a version.
        assert!(parse_version(CURRENT).is_some(), "{CURRENT}");
    }

    #[test]
    fn updater_revisions_every_change() {
        let u = Updater::default();
        assert_eq!(u.state(), State::Unknown);
        assert_eq!(u.revision(), 0);
        u.set(State::Checking);
        u.set(State::UpToDate);
        assert_eq!(u.state(), State::UpToDate);
        assert_eq!(u.revision(), 2);
    }

    #[test]
    fn an_install_that_cannot_start_is_reported_in_the_state_and_the_log() {
        let dir = std::env::temp_dir().join(format!("maxtokens-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("update.log");
        let u = Updater::default();
        u.set(State::Available("0.1.1".into()));
        let err = install_failed(
            &u,
            "0.1.1",
            &log,
            "cannot start the update installer: boom".into(),
        )
        .unwrap_err();
        assert_eq!(err, "cannot start the update installer: boom");
        assert_eq!(
            u.state(),
            State::InstallFailed("0.1.1".into()),
            "the click is answered in the menu, not only on stderr"
        );
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(
            text.contains("update to v0.1.1 did not start") && text.contains("boom"),
            "{text}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn menu_items_follow_the_state() {
        assert_eq!(install_item(&State::Unknown), None);
        assert_eq!(install_item(&State::Checking), None);
        assert_eq!(install_item(&State::UpToDate), None);
        assert_eq!(install_item(&State::Failed("x".into())), None);
        let available = State::Available("0.1.1".into());
        assert_eq!(
            install_item(&available),
            Some(("Install update v0.1.1".into(), true))
        );
        assert_eq!(
            install_item(&State::Installing("0.1.1".into())),
            Some(("Installing v0.1.1…".into(), false))
        );
        assert_eq!(
            install_item(&State::InstallFailed("0.1.1".into())),
            Some(("Install update v0.1.1".into(), true)),
            "the item stays after a failed install"
        );

        assert_eq!(status_line(&State::Unknown), None);
        assert_eq!(
            status_line(&State::Checking).as_deref(),
            Some("Checking for updates…")
        );
        assert_eq!(
            status_line(&State::UpToDate),
            Some(format!("Up to date (v{CURRENT})"))
        );
        assert_eq!(
            status_line(&available),
            Some(format!("v0.1.1 available (running v{CURRENT})"))
        );
        assert_eq!(
            status_line(&State::Failed("rate limited".into())).as_deref(),
            Some("Update check failed: rate limited")
        );
        let (a, s) = (
            status_line(&State::Installing("0.1.1".into())).unwrap(),
            status_line(&State::InstallFailed("0.1.1".into())).unwrap(),
        );
        assert!(a.contains("restarts"), "{a}");
        assert!(s.contains("update.log") && s.contains("MaxTokens"), "{s}");
    }

    #[test]
    fn the_settings_view_mirrors_the_tray() {
        let v = view(&State::Unknown);
        assert_eq!(
            (v.state, v.version, v.install.clone()),
            ("unknown", None, None)
        );
        assert!(v.status.is_none());
        assert_eq!(v.current, CURRENT);

        let v = view(&State::Available("0.2.0".into()));
        assert_eq!(v.state, "available");
        assert_eq!(v.version.as_deref(), Some("0.2.0"));
        assert_eq!(v.install, Some(("Install update v0.2.0".into(), true)));
        assert!(v.status.as_deref().unwrap().contains("available"));

        let v = view(&State::Installing("0.2.0".into()));
        assert_eq!(v.state, "installing");
        assert_eq!(v.install, Some(("Installing v0.2.0…".into(), false)));

        assert_eq!(view(&State::Checking).state, "checking");
        assert_eq!(view(&State::UpToDate).state, "up_to_date");
        assert_eq!(view(&State::Failed("x".into())).state, "failed");
        assert!(view(&State::Failed("x".into()))
            .status
            .as_deref()
            .unwrap()
            .contains("x"));
        assert_eq!(
            view(&State::InstallFailed("0.2.0".into())).state,
            "install_failed"
        );
        assert_eq!(
            view(&State::InstallFailed("0.2.0".into())).install,
            Some(("Install update v0.2.0".into(), true)),
            "a failed install can be retried"
        );
        let json = serde_json::to_string(&view(&State::Available("0.2.0".into()))).unwrap();
        assert!(
            json.contains("\"state\":\"available\"") && json.contains("\"version\":\"0.2.0\""),
            "{json}"
        );
    }

    #[test]
    fn installer_command_runs_the_official_installer_as_a_file() {
        let script = installer_script();
        // Runs as a file: `irm | iex` cannot carry a param() block on PS 5.1 —
        // and that 5.1 fallback needs -UseBasicParsing.
        assert!(script.starts_with("$ErrorActionPreference = 'Stop';"));
        assert!(script.contains(&format!("irm {INSTALLER_URL} -UseBasicParsing -OutFile $p")));
        assert!(script.contains("& $p"));
        assert!(script.contains("finally"));
        assert!(script.contains("Remove-Item -LiteralPath $p"));
        assert!(!script.contains("| iex"));
        assert!(
            !script.contains(RELEASES_URL),
            "it downloads the script, not a page"
        );
        assert_eq!(installer_script(), script, "deterministic");

        let args = installer_args();
        assert_eq!(
            &args[..5],
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command"
            ]
        );
        assert_eq!(args[5], script);
        assert_eq!(args.len(), 6);
        assert!(INSTALLER_URL.ends_with("main/tools/install.ps1"));
        assert!(RELEASES_URL.contains(REPO) && LATEST_URL.contains(&format!("repos/{REPO}/")));
    }

    #[cfg(windows)]
    #[test]
    fn log_lives_next_to_the_exe() {
        let log = update_log_path();
        assert_eq!(log.file_name().and_then(|n| n.to_str()), Some("update.log"));
        assert!(log.starts_with(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(INSTALL_DIR)
        ));
    }
}
