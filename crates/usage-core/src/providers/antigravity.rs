//! Google Antigravity (Antigravity app / `agy` CLI) quota through the
//! **official Antigravity CLI**.
//!
//! MaxTokens never reads an Antigravity OAuth token and never calls Google's
//! Cloud Code API itself. All authenticated traffic stays inside the official
//! `agy` tool: this adapter runs `agy usage --json` (CLI 1.5.22+) and parses
//! its reported groups. On a Windows machine with WSL selected, the command is
//! launched inside that distro via `wsl.exe`; otherwise `agy` runs directly on
//! the host. The CLI owns login, token refresh and its own request identity.
//!
//! Output shape (hand-written, synthetic):
//! { "status": "SUCCESS",
//!   "command": { "name": "usage", "data": { "groups": [ {
//!       "name": "Gemini Models", "buckets": [
//!         { "id": "gemini-weekly", "window": "weekly",
//!           "remaining_fraction": 0.6, "reset_time": "2026-12-20T04:26:32Z" }, … ] } ] } } }
//!
//! Fractions are remaining (0–1); MaxTokens stores
//! `used_percent = (1 - remaining_fraction) * 100`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::model::{clamp_percent, Provider, QuotaWindow, Scope, WindowStatus};

const TOKEN_FILE: &str = "antigravity-oauth-token";
const DESKTOP_TOKEN_FILE: &str = "jetski-standalone-oauth-token";
const CLI_TIMEOUT: Duration = Duration::from_secs(90);
const CLI_UPDATE_HINT: &str = "Update Antigravity CLI to 1.5.22+ (`agy usage --json`), or open \
     Antigravity and sign in again.";

/// Runs the official Antigravity CLI for a login root and returns its stdout.
type Runner = Box<dyn Fn(&Path) -> Result<String> + Send + Sync>;

/// The Antigravity adapter. Holds the selected login root (usually `~/.gemini`)
/// and the official-CLI runner; every poll asks `agy usage --json` for quota.
pub struct Antigravity {
    home: PathBuf,
    runner: Runner,
}

impl Antigravity {
    /// Production adapter: runs the official `agy` CLI (or `wsl.exe … agy` for
    /// a WSL UNC login root).
    pub fn new(home: impl Into<PathBuf>) -> Antigravity {
        Antigravity::with_runner(home, run_official_usage)
    }

    /// Adapter over an injected official-CLI runner (tests).
    pub fn with_runner(
        home: impl Into<PathBuf>,
        runner: impl Fn(&Path) -> Result<String> + Send + Sync + 'static,
    ) -> Antigravity {
        Antigravity {
            home: home.into(),
            runner: Box::new(runner),
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }
}

impl crate::provider::Provider for Antigravity {
    fn id(&self) -> &str {
        Provider::Antigravity.id()
    }

    fn usage(&self) -> Result<Vec<QuotaWindow>> {
        let stdout = (self.runner)(&self.home)?;
        parse_usage(&stdout)
    }
}

/// Where Antigravity keeps its login: `$ANTIGRAVITY_HOME` when set, else
/// `~/.gemini` (profile directory `USERPROFILE` on Windows, `HOME` elsewhere).
pub fn resolve_home() -> Option<PathBuf> {
    let env_home = std::env::var("ANTIGRAVITY_HOME").ok();
    resolve_home_from(env_home.as_deref(), env_dir("HOME"), env_dir("USERPROFILE"))
}

fn env_dir(var: &str) -> Option<PathBuf> {
    let raw = std::env::var_os(var)?;
    if raw.is_empty() {
        None
    } else {
        Some(PathBuf::from(raw))
    }
}

/// [`resolve_home`] over explicit inputs (tests; no environment access).
fn resolve_home_from(
    antigravity_home_env: Option<&str>,
    home: Option<PathBuf>,
    userprofile: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(env) = antigravity_home_env
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(PathBuf::from(env));
    }
    let primary = if cfg!(target_os = "windows") {
        userprofile.or(home)
    } else {
        home.or(userprofile)
    };
    primary.map(|dir| dir.join(".gemini"))
}

/// The effective Antigravity login root for a saved selection (the `.gemini`
/// folder or a token file path); falls back to [`resolve_home`].
pub fn resolve_home_with_override(override_path: Option<&Path>) -> Option<PathBuf> {
    match override_path {
        Some(path) => Some(path.to_path_buf()),
        None => resolve_home(),
    }
}

/// Candidate token files under a login root; a path that already names one of
/// the token files refers to that file directly. Used only to check whether a
/// login location exists and to identify the provider's home — never read.
fn token_files(home: &Path) -> Vec<PathBuf> {
    let name = home.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.eq_ignore_ascii_case(TOKEN_FILE) || name.eq_ignore_ascii_case(DESKTOP_TOKEN_FILE) {
        return vec![home.to_path_buf()];
    }
    vec![
        home.join("antigravity-cli").join(TOKEN_FILE),
        home.join(DESKTOP_TOKEN_FILE),
    ]
}

/// File metadata only. File contents are private to the official CLI.
pub fn has_auth_file(home: &Path) -> bool {
    token_files(home).iter().any(|path| path.is_file())
}

/// Discover possible logins without opening files or querying a credential
/// store. A native CLI can keep its entire session in the OS store, leaving
/// just a profile directory. Only a successful usage call confirms login.
pub fn has_local_login(home: &Path) -> bool {
    if has_auth_file(home) {
        return true;
    }
    #[cfg(windows)]
    if wsl_distro_from_home(home).is_some() {
        // A Windows agy installation says nothing about the selected distro.
        return home.join("antigravity-cli").is_dir();
    }
    home.is_dir() && agy_binary().is_some()
}

// --- official CLI invocation ------------------------------------------------

/// Extracts the distro name from a `\\wsl.localhost\<distro>\…` or
/// `\\wsl$\<distro>\…` login root.
#[cfg(any(windows, test))]
fn wsl_distro_from_home(home: &Path) -> Option<String> {
    let raw = home.to_string_lossy();
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with(r"\\wsl.localhost\") {
        &trimmed[r"\\wsl.localhost\".len()..]
    } else if lower.starts_with(r"\\wsl$\") {
        &trimmed[r"\\wsl$\".len()..]
    } else {
        return None;
    };
    let distro = rest.split(['\\', '/']).next()?.trim();
    (!distro.is_empty()).then(|| distro.to_string())
}

/// The shell script run inside WSL: asks the official `agy` CLI for quota
/// output from the distro home. No token is read or exported by MaxTokens.
#[cfg(any(windows, all(test, unix)))]
const WSL_AGY_SCRIPT: &str = r#"cd "$HOME" 2>/dev/null || exit 1
if [ -n "$ANTIGRAVITY_CLI_PATH" ]; then
  agy_path=$ANTIGRAVITY_CLI_PATH
elif [ -x "$HOME/.local/bin/agy" ]; then
  agy_path=$HOME/.local/bin/agy
else
  agy_path=$(command -v agy)
fi
case "$agy_path" in
  /*) exec "$agy_path" usage --json ;;
esac
exit 127"#;

/// Resolve the installed CLI independently of the selected login folder.
/// Never search beside a portable MaxTokens exe or in the working directory.
fn agy_binary() -> Option<PathBuf> {
    if let Some(path) = env_dir("ANTIGRAVITY_CLI_PATH") {
        return (path.is_absolute() && path.is_file()).then_some(path);
    }
    let (profile, name) = if cfg!(windows) {
        ("USERPROFILE", "agy.exe")
    } else {
        ("HOME", "agy")
    };
    let local_bin = env_dir(profile).map(|home| home.join(".local/bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    local_bin
        .into_iter()
        .chain(std::env::split_paths(&path))
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn official_usage_command(home: &Path) -> Result<Command> {
    #[cfg(windows)]
    if let Some(distro) = wsl_distro_from_home(home) {
        let mut command = super::wsl_command()?;
        command.args(["-d", &distro, "-e", "sh", "-c", WSL_AGY_SCRIPT]);
        let temp = std::env::temp_dir();
        if temp.is_dir() {
            command.current_dir(temp);
        }
        return Ok(command);
    }
    let mut command = Command::new(agy_binary().ok_or_else(cli_not_found)?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command.args(["usage", "--json"]);
    if let Some(dir) = home.parent() {
        if dir.is_dir() {
            command.current_dir(dir);
        }
    }
    Ok(command)
}

fn run_official_usage(home: &Path) -> Result<String> {
    let mut command = official_usage_command(home)?;
    run_with_timeout(&mut command, CLI_TIMEOUT)
}

fn cli_not_found() -> Error {
    Error::Other(
        "antigravity: official Antigravity CLI (`agy`) was not found. \
         Install CLI 1.5.22+ or set ANTIGRAVITY_CLI_PATH to its absolute path, then Recheck."
            .to_string(),
    )
}

fn run_with_timeout(command: &mut Command, timeout: Duration) -> Result<String> {
    command
        .env_remove("OPENCODE_GO_API_KEY")
        .env_remove("ZAI_API_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            cli_not_found()
        } else {
            Error::Other(format!(
                "antigravity: cannot run the official `agy` CLI: {e}"
            ))
        }
    })?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        stdout.read_to_end(&mut buf).map(|_| buf)
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() || out_reader.is_finished() => break status,
            // A descendant may still have stdout open. Never block on the reader
            // beyond the deadline, even after the launcher has exited.
            Ok(_) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::Other(
                        "antigravity: `agy usage --json` timed out — run `agy` once to sign in \
                         and check the CLI, then Recheck."
                            .to_string(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Other(format!(
                    "antigravity: cannot wait for the official `agy` CLI: {e}"
                )));
            }
        }
    };
    if !status.success() {
        return Err(Error::Other(format!(
            "antigravity: official `agy usage --json` failed (exit {}). {}",
            status.code().unwrap_or(-1),
            CLI_UPDATE_HINT
        )));
    }
    let stdout = out_reader
        .join()
        .ok()
        .and_then(|result| result.ok())
        .ok_or_else(|| Error::Other("antigravity: cannot read CLI output".into()))?;
    String::from_utf8(stdout).map_err(|_| {
        Error::protocol(
            Provider::Antigravity.id(),
            "Antigravity CLI returned non-UTF-8 JSON",
        )
    })
}

// --- output parsing ---------------------------------------------------------

#[derive(Deserialize)]
struct CliOutput {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    command: Option<CommandOutput>,
}

#[derive(Deserialize)]
struct CommandOutput {
    #[serde(default)]
    data: Option<UsageData>,
}

#[derive(Deserialize)]
struct UsageData {
    #[serde(default)]
    groups: Vec<Group>,
    #[serde(default)]
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Group {
    #[serde(default, alias = "displayName", alias = "display_name")]
    name: Option<String>,
    #[serde(default)]
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Bucket {
    #[serde(default, alias = "bucketId", alias = "bucket_id")]
    id: Option<String>,
    #[serde(default)]
    window: Option<String>,
    #[serde(default, alias = "remainingFraction", alias = "remaining_fraction")]
    remaining_fraction: Option<serde_json::Value>,
    #[serde(default, alias = "resetTime", alias = "reset_time")]
    reset_time: Option<String>,
    #[serde(default)]
    disabled: Option<bool>,
}

/// Parses the JSON printed by `agy usage --json` into normalized windows.
pub fn parse_usage(body: &str) -> Result<Vec<QuotaWindow>> {
    let output: CliOutput = serde_json::from_str(body).map_err(|e| {
        Error::protocol(
            Provider::Antigravity.id(),
            format!(
                "cannot parse `agy usage --json` output at line {}, column {}",
                e.line(),
                e.column()
            ),
        )
    })?;
    if output
        .status
        .as_deref()
        .is_some_and(|status| !status.eq_ignore_ascii_case("SUCCESS"))
    {
        return Err(Error::protocol(
            Provider::Antigravity.id(),
            "`agy usage --json` did not report success",
        ));
    }
    let Some(data) = output.command.and_then(|command| command.data) else {
        return Err(Error::protocol(
            Provider::Antigravity.id(),
            "`agy usage --json` returned no command data",
        ));
    };
    let mut groups: Vec<(usize, Group)> = data.groups.into_iter().enumerate().collect();
    if !data.buckets.is_empty() {
        groups.push((
            usize::MAX,
            Group {
                name: Some("Other".to_string()),
                buckets: data.buckets,
            },
        ));
    }
    groups.sort_by_key(|(_, group)| group_order(group.name.as_deref()));

    let mut windows = Vec::new();
    for (_, group) in groups {
        let group_name = group.name.unwrap_or_default();
        let short = group_short(&group_name);
        let mut buckets = group.buckets;
        // 5-hour windows always come before weekly ones within each group.
        buckets.sort_by_key(|bucket| bucket_window(bucket).map_or(2, window_rank));
        for bucket in buckets {
            let Some(window) = bucket_window(&bucket) else {
                continue;
            };
            let Some(fraction) = bucket_fraction(&bucket) else {
                continue;
            };
            let id = bucket
                .id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("{}-{window}", slug(&group_name)));
            let label = format!("{short} {}", window_label(window));
            let used = clamp_percent((1.0 - fraction) * 100.0);
            windows.push(
                QuotaWindow::new(&id, &label, used, Scope::Shared)
                    .resets_at(parse_reset(bucket.reset_time.as_deref()))
                    .status(if fraction <= 0.0 {
                        WindowStatus::RateLimited
                    } else {
                        WindowStatus::Ok
                    }),
            );
        }
    }
    if windows.is_empty() {
        return Err(Error::protocol(
            Provider::Antigravity.id(),
            "`agy usage --json` has no supported quota windows",
        ));
    }
    Ok(windows)
}

fn group_order(name: Option<&str>) -> usize {
    let lower = name.unwrap_or_default().to_ascii_lowercase();
    if lower.contains("gemini") {
        0
    } else if lower.contains("claude") || lower.contains("gpt") {
        1
    } else {
        2
    }
}

fn group_short(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("gemini") {
        "Gemini".to_string()
    } else if lower.contains("claude") && lower.contains("gpt") {
        "Claude/GPT".to_string()
    } else if name.trim().is_empty() {
        "Other".to_string()
    } else {
        name.trim().to_string()
    }
}

fn window_label(window: &str) -> &'static str {
    match window {
        "5h" => "5-hour",
        "weekly" => "Weekly",
        _ => "Limit",
    }
}

fn window_rank(window: &str) -> u8 {
    match window {
        "5h" => 0,
        "weekly" => 1,
        _ => 2,
    }
}

fn bucket_window(bucket: &Bucket) -> Option<&'static str> {
    let window = bucket
        .window
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_ascii_lowercase();
    match window.as_str() {
        "5h" | "5-hour" | "five_hour" | "five-hour" => return Some("5h"),
        "weekly" | "week" | "7d" => return Some("weekly"),
        _ => {}
    }
    let id = bucket
        .id
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if id.contains("weekly") {
        Some("weekly")
    } else if id.contains("5h") || id.contains("five") {
        Some("5h")
    } else {
        None
    }
}

fn bucket_fraction(bucket: &Bucket) -> Option<f64> {
    let disabled = bucket.disabled == Some(true);
    match &bucket.remaining_fraction {
        None | Some(serde_json::Value::Null) => Some(if disabled { 0.0 } else { 1.0 }),
        Some(serde_json::Value::Number(number)) => number
            .as_f64()
            .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
            .map(|value| if disabled { 0.0 } else { value }),
        _ => None,
    }
}

fn parse_reset(value: Option<&str>) -> Option<DateTime<Utc>> {
    let value = value?.trim();
    if value.is_empty() || value == "1970-01-01T00:00:00Z" {
        return None;
    }
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "group".to_string()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Provider as _;
    use std::fs;
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn fixture() -> String {
        std::fs::read_to_string(format!(
            "{}/fixtures/antigravity_quota.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    fn temp_home(token: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "maxtokens-antigravity-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        if let Some(token) = token {
            let cli = dir.join("antigravity-cli");
            fs::create_dir_all(&cli).unwrap();
            fs::write(cli.join(TOKEN_FILE), token).unwrap();
        }
        dir
    }

    #[test]
    fn parse_usage_maps_groups_buckets_and_reset_times() {
        let windows = parse_usage(&fixture()).unwrap();
        let summary: Vec<(&str, &str, f64)> = windows
            .iter()
            .map(|w| (w.id.as_str(), w.label.as_str(), w.used_percent))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("gemini-5h", "Gemini 5-hour", 75.0),
                ("gemini-weekly", "Gemini Weekly", 40.0),
                ("3p-5h", "Claude/GPT 5-hour", 0.0),
                ("3p-weekly", "Claude/GPT Weekly", 0.0),
            ]
        );
        assert_eq!(
            windows[1].resets_at.unwrap().to_rfc3339(),
            "2026-12-20T04:26:32+00:00"
        );
        assert!(windows[2].resets_at.is_none());
        assert_eq!(windows[1].status, WindowStatus::Ok);
    }

    #[test]
    fn parse_usage_handles_missing_fractions_disabled_and_top_level_buckets() {
        let body = r#"{
          "status": "SUCCESS",
          "command": { "name": "usage", "data": {
            "groups": [
              { "name": "Gemini Models", "buckets": [
                { "id": "gemini-5h", "window": "5h", "remaining_fraction": null },
                { "id": "gemini-weekly", "window": "weekly", "remaining_fraction": null, "disabled": true }
              ]}
            ],
            "buckets": [
              { "id": "other-5h", "window": "5h", "remaining_fraction": 0.5, "reset_time": "1970-01-01T00:00:00Z" }
            ]
          }}
        }"#;
        let windows = parse_usage(body).unwrap();
        assert_eq!(windows.len(), 3, "{windows:?}");
        assert_eq!(windows[0].used_percent, 0.0);
        assert_eq!(windows[1].used_percent, 100.0);
        assert!(windows[1].is_limited());
        assert_eq!(windows[2].label, "Other 5-hour");
        assert_eq!(windows[2].used_percent, 50.0);
        assert!(windows[2].resets_at.is_none(), "epoch means unset");
        assert_eq!(windows[2].id, "other-5h");
    }

    #[test]
    fn parse_usage_rejects_malformed_and_failed_cli_output() {
        let err = parse_usage("not json").unwrap_err().to_string();
        assert!(err.contains("cannot parse `agy usage --json`"), "{err}");
        let err = parse_usage(r#"{"status":"SUCCESS","command":{"data":{"groups":[]}}}"#)
            .unwrap_err()
            .to_string();
        assert!(err.contains("no supported quota windows"), "{err}");
        let err = parse_usage(r#"{"status":"FAILED","command":{"data":{"groups":[]}}}"#)
            .unwrap_err()
            .to_string();
        assert!(err.contains("did not report success"), "{err}");
        let err = parse_usage(r#"{"status":"SUCCESS"}"#)
            .unwrap_err()
            .to_string();
        assert!(err.contains("returned no command data"), "{err}");
        let err = parse_usage(
            r#"{"status":"SUCCESS","command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"window":"5h","remaining_fraction":2}]}]}}}"#,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("no supported quota windows"), "{err}");
    }

    #[test]
    fn malformed_cli_output_does_not_expose_account_data() {
        let error = parse_usage(r#"{"command":"private-value"}"#).unwrap_err();
        assert!(!error.to_string().contains("private-value"));
    }

    #[cfg(unix)]
    #[test]
    fn wsl_script_uses_only_usage_json_and_fails_closed_on_bad_override() {
        use std::os::unix::fs::PermissionsExt;
        let home = temp_home(None);
        let bin = home.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        let agy = bin.join("agy");
        fs::write(&agy, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
        fs::set_permissions(&agy, fs::Permissions::from_mode(0o700)).unwrap();
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("HOME", &home)
            .env("PATH", &bin)
            .args(["-c", WSL_AGY_SCRIPT]);
        assert_eq!(
            run_with_timeout(&mut command, Duration::from_secs(3)).unwrap(),
            "usage\n--json\n"
        );
        command.env("ANTIGRAVITY_CLI_PATH", "relative");
        assert!(run_with_timeout(&mut command, Duration::from_secs(3)).is_err());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn adapter_passes_the_login_root_to_the_official_cli_runner() {
        let home = temp_home(None);
        let seen = Arc::new(Mutex::new(None));
        let seen_by_runner = Arc::clone(&seen);
        let home_for_runner = home.clone();
        let adapter = Antigravity::with_runner(home.clone(), move |root| {
            assert_eq!(root, home_for_runner.as_path());
            *seen_by_runner.lock().unwrap() = Some(root.to_path_buf());
            Ok(fixture())
        });
        let windows = adapter.usage().unwrap();
        assert_eq!(windows.len(), 4);
        assert_eq!(adapter.home(), home.as_path());
        assert_eq!(seen.lock().unwrap().as_deref(), Some(home.as_path()));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn runner_errors_are_returned_without_network_or_token_handling() {
        let home = temp_home(Some("malformed-but-never-read"));
        let adapter =
            Antigravity::with_runner(home.clone(), |_| Err(Error::Other("cli says no".into())));
        let err = adapter.usage().unwrap_err().to_string();
        assert_eq!(err, "cli says no");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn discovery_accepts_a_file_marker_without_parsing_it() {
        let malformed = temp_home(Some("not json — never parsed"));
        assert!(has_local_login(&malformed));
        fs::remove_dir_all(&malformed).unwrap();

        let missing = temp_home(None);
        assert!(!has_local_login(&missing.join("absent")));
        fs::remove_dir_all(&missing).unwrap();
    }

    #[test]
    fn extracts_a_wsl_distro_from_unc_login_roots() {
        assert_eq!(
            wsl_distro_from_home(Path::new(r"\\wsl.localhost\Ubuntu-24.04\home\u\.gemini")),
            Some("Ubuntu-24.04".to_string())
        );
        assert_eq!(
            wsl_distro_from_home(Path::new(r"\\wsl$\Debian\home\u\.gemini")),
            Some("Debian".to_string())
        );
        assert_eq!(wsl_distro_from_home(Path::new(r"C:\Users\u\.gemini")), None);
        assert_eq!(wsl_distro_from_home(Path::new("/home/u/.gemini")), None);
    }

    #[test]
    fn a_manual_override_accepts_a_directory_or_token_file() {
        let dir = Path::new("custom-gemini");
        assert_eq!(
            resolve_home_with_override(Some(dir)),
            Some(dir.to_path_buf())
        );
        assert_eq!(
            resolve_home_with_override(Some(&dir.join(TOKEN_FILE))),
            Some(dir.join(TOKEN_FILE))
        );
        assert_eq!(
            token_files(&dir.join(TOKEN_FILE)),
            vec![dir.join(TOKEN_FILE)]
        );
    }

    #[test]
    fn resolve_home_from_prefers_the_antigravity_home_override() {
        assert_eq!(
            resolve_home_from(
                Some("  /x/.gemini  "),
                Some(PathBuf::from("/home/u")),
                Some(PathBuf::from("/users/u"))
            ),
            Some(PathBuf::from("/x/.gemini"))
        );
        let default = resolve_home_from(
            None,
            Some(PathBuf::from("/home/u")),
            Some(PathBuf::from("/users/u")),
        );
        if cfg!(target_os = "windows") {
            assert_eq!(default, Some(PathBuf::from("/users/u").join(".gemini")));
        } else {
            assert_eq!(default, Some(PathBuf::from("/home/u").join(".gemini")));
        }
        assert_eq!(resolve_home_from(None, None, None), None);
    }

    #[test]
    fn official_cli_parse_helpers_cover_aliases() {
        let body = r#"{
          "status": "SUCCESS",
          "command": { "name": "usage", "data": { "groups": [
            { "name": "Claude and GPT models", "buckets": [
              { "id": "3p-5h", "window": "5h", "remaining_fraction": 0.5, "reset_time": "2026-12-16T21:25:56Z" }
            ]},
            { "displayName": "Gemini Models", "buckets": [
              { "bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.25, "resetTime": "2026-12-20T04:26:32Z" }
            ]}
          ]}}
        }"#;
        let windows = parse_usage(body).unwrap();
        assert_eq!(windows[0].label, "Gemini Weekly");
        assert_eq!(windows[0].used_percent, 75.0);
        assert_eq!(windows[1].label, "Claude/GPT 5-hour");
        assert_eq!(windows[1].used_percent, 50.0);
    }
}
