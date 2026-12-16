//! Auto-detection of local-CLI login locations for the settings view.
//!
//! The user picks an environment (`Windows` or `WSL`); this module resolves
//! that environment's login root for the provider:
//!
//! * Codex — the folder holding `auth.json`: local `CODEX_HOME` or
//!   `%USERPROFILE%\.codex` on Windows; `${CODEX_HOME:-$HOME/.codex}` in WSL.
//! * Antigravity — the folder holding its token files (`~/.gemini`):
//!   `%USERPROFILE%\.gemini` on Windows (the app also uses the Windows
//!   Credential Manager); `$HOME/.gemini` in WSL.
//!
//! WSL discovery asks `wsl.exe` for the distro list and each distro's login
//! root, preferring the first distro whose login is usable, and returns the
//! equivalent `\\wsl.localhost\<distro>\...` path.

use std::path::PathBuf;

use usage_core::model::Provider;

/// Which environment a local-CLI provider's login is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginEnv {
    Windows,
    Wsl,
}

impl LoginEnv {
    pub fn label(self) -> &'static str {
        match self {
            LoginEnv::Windows => "Windows",
            LoginEnv::Wsl => "WSL",
        }
    }

    /// The environment a resolved path belongs to (a WSL UNC path is `Wsl`).
    pub fn from_path(path: &str) -> LoginEnv {
        if is_wsl_path(path) {
            LoginEnv::Wsl
        } else {
            LoginEnv::Windows
        }
    }
}

/// Whether `path` is a WSL UNC path (`\\wsl.localhost\...` or `\\wsl$\...`).
pub fn is_wsl_path(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    lower.starts_with(r"\\wsl.localhost\") || lower.starts_with(r"\\wsl$\")
}

/// Detects the login root for `provider` in `env`.
pub fn detect(provider: Provider, env: LoginEnv) -> Result<PathBuf, String> {
    match (provider, env) {
        (Provider::Codex, LoginEnv::Windows) => detect_windows_codex_home()
            .ok_or_else(|| "cannot locate your Windows home folder".to_string()),
        (Provider::Codex, LoginEnv::Wsl) => detect_wsl_home(Provider::Codex),
        (Provider::Antigravity, LoginEnv::Windows) => detect_windows_antigravity_home()
            .ok_or_else(|| "cannot locate your Windows home folder".to_string()),
        (Provider::Antigravity, LoginEnv::Wsl) => detect_wsl_home(Provider::Antigravity),
        _ => Err(format!(
            "{}: login location detection is not supported for this provider",
            provider.id()
        )),
    }
}

fn env_dir(var: &str) -> Option<PathBuf> {
    let raw = std::env::var_os(var)?;
    if raw.is_empty() {
        None
    } else {
        Some(PathBuf::from(raw))
    }
}

fn windows_profile_dir(home: Option<PathBuf>, userprofile: Option<PathBuf>) -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        userprofile.or(home)
    } else {
        home.or(userprofile)
    }
}

fn detect_windows_codex_home() -> Option<PathBuf> {
    let env_home = std::env::var("CODEX_HOME").ok();
    windows_home_from(env_home.as_deref(), env_dir("HOME"), env_dir("USERPROFILE"))
}

fn windows_home_from(
    codex_home_env: Option<&str>,
    home: Option<PathBuf>,
    userprofile: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(env) = codex_home_env
        .map(str::trim)
        .filter(|path| !path.is_empty() && !is_wsl_path(path))
    {
        return Some(PathBuf::from(env));
    }
    windows_profile_dir(home, userprofile).map(|dir| dir.join(".codex"))
}

fn detect_windows_antigravity_home() -> Option<PathBuf> {
    let env_home = std::env::var("ANTIGRAVITY_HOME").ok();
    antigravity_home_from(env_home.as_deref(), env_dir("HOME"), env_dir("USERPROFILE"))
}

fn antigravity_home_from(
    antigravity_home_env: Option<&str>,
    home: Option<PathBuf>,
    userprofile: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(env) = antigravity_home_env
        .map(str::trim)
        .filter(|path| !path.is_empty() && !is_wsl_path(path))
    {
        return Some(PathBuf::from(env));
    }
    windows_profile_dir(home, userprofile).map(|dir| dir.join(".gemini"))
}

#[cfg(windows)]
fn wsl_home_script(provider: Provider) -> &'static str {
    match provider {
        Provider::Antigravity => r#"printf '%s\n' "$HOME/.gemini""#,
        _ => r#"printf '%s\n' "${CODEX_HOME:-$HOME/.codex}""#,
    }
}

#[cfg(windows)]
fn wsl_command() -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new("wsl.exe");
    // A GUI-subsystem process must not flash a console window for the probe.
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

#[cfg(windows)]
fn detect_wsl_home(provider: Provider) -> Result<PathBuf, String> {
    let list = wsl_command()
        .args(["-l", "-q"])
        .output()
        .map_err(|e| format!("cannot run wsl.exe: {e}"))?;
    if !list.status.success() {
        return Err(format!(
            "wsl.exe could not list distributions: {}",
            stderr_text(&list.stderr)
        ));
    }
    let distros = parse_wsl_distros(&decode_wsl_output(&list.stdout));
    if distros.is_empty() {
        return Err("no WSL distributions are installed".to_string());
    }

    let script = wsl_home_script(provider);
    let mut first: Option<PathBuf> = None;
    let mut last_error: Option<String> = None;
    for distro in distros {
        let output = match wsl_command()
            .args(["-d", &distro, "-e", "sh", "-c", script])
            .output()
        {
            Ok(output) if output.status.success() => output,
            Ok(output) => {
                last_error = Some(format!("{distro}: {}", stderr_text(&output.stderr)));
                continue;
            }
            Err(e) => {
                last_error = Some(format!("cannot run wsl.exe: {e}"));
                break;
            }
        };
        let posix_home = decode_wsl_output(&output.stdout).trim().to_string();
        let path = match wsl_unc_path(&distro, &posix_home) {
            Ok(path) => path,
            Err(e) => {
                last_error = Some(format!("{distro}: {e}"));
                continue;
            }
        };
        if usage_core::providers::has_local_login(provider, &path) {
            return Ok(path);
        }
        if first.is_none() {
            first = Some(path);
        }
    }
    first.ok_or_else(|| {
        last_error.unwrap_or_else(|| "no WSL distribution reported a login folder".to_string())
    })
}

#[cfg(not(windows))]
fn detect_wsl_home(provider: Provider) -> Result<PathBuf, String> {
    let _ = provider;
    Err("WSL login detection is only available on Windows".to_string())
}

#[cfg(windows)]
fn stderr_text(bytes: &[u8]) -> String {
    let text = decode_wsl_output(bytes);
    let text = text.trim();
    if text.is_empty() {
        "unknown error".to_string()
    } else {
        text.to_string()
    }
}

/// Decodes `wsl.exe` output: `-l -q` is UTF-16LE, while command output is
/// UTF-8. UTF-16LE lines contain NUL bytes for their ASCII parts.
#[cfg(any(windows, test))]
fn decode_wsl_output(bytes: &[u8]) -> String {
    if bytes.contains(&0) && bytes.len().is_multiple_of(2) {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(any(windows, test))]
fn parse_wsl_distros(text: &str) -> Vec<String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Builds `\\wsl.localhost\<distro>\<posix_home with / -> \>` for a WSL
/// login folder.
pub fn wsl_unc_path(distro: &str, posix_home: &str) -> Result<PathBuf, String> {
    let distro = distro.trim();
    let posix = posix_home.trim();
    if distro.is_empty() {
        return Err("WSL reported no distribution name".to_string());
    }
    if !posix.starts_with('/') {
        return Err(format!("WSL reported a non-absolute login folder: {posix}"));
    }
    let tail = posix.trim_start_matches('/').trim_end_matches('/');
    let unc = if tail.is_empty() {
        format!(r"\\wsl.localhost\{distro}")
    } else {
        format!(r"\\wsl.localhost\{distro}\{}", tail.replace('/', r"\"))
    };
    Ok(PathBuf::from(unc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_wsl_unc_paths_from_windows_paths() {
        assert!(is_wsl_path(r"\\wsl.localhost\Ubuntu-24.04\home\u\.codex"));
        assert!(is_wsl_path(r"\\WSL$\Ubuntu\home\u\.gemini"));
        assert!(!is_wsl_path(r"C:\Users\u\.codex"));
        assert_eq!(
            LoginEnv::from_path(r"\\wsl.localhost\Ubuntu-24.04\home\u\.codex"),
            LoginEnv::Wsl
        );
        assert_eq!(LoginEnv::from_path(r"C:\Users\u\.codex"), LoginEnv::Windows);
    }

    #[test]
    fn windows_detection_ignores_wsl_overrides() {
        let profile = PathBuf::from("/users/u");
        assert_eq!(
            windows_home_from(
                Some(r"\\wsl.localhost\Ubuntu-24.04\home\u\.codex"),
                None,
                Some(profile.clone())
            ),
            Some(profile.join(".codex"))
        );
        assert_eq!(
            windows_home_from(
                Some(r"C:\custom\.codex"),
                None,
                Some(PathBuf::from("/users/u"))
            ),
            Some(PathBuf::from(r"C:\custom\.codex"))
        );
        assert_eq!(
            windows_home_from(Some("   "), None, Some(PathBuf::from("/users/u"))),
            Some(PathBuf::from("/users/u").join(".codex"))
        );
        assert_eq!(
            antigravity_home_from(
                Some(r"\\wsl.localhost\Ubuntu-24.04\home\u\.gemini"),
                None,
                Some(PathBuf::from("/users/u"))
            ),
            Some(PathBuf::from("/users/u").join(".gemini"))
        );
        assert_eq!(
            antigravity_home_from(
                Some(r"C:\custom\.gemini"),
                None,
                Some(PathBuf::from("/users/u"))
            ),
            Some(PathBuf::from(r"C:\custom\.gemini"))
        );
    }

    #[test]
    fn decodes_utf16le_wsl_list_output_and_utf8_command_output() {
        let mut utf16 = Vec::new();
        for unit in "Ubuntu-24.04\r\n".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_wsl_output(&utf16), "Ubuntu-24.04\r\n");
        assert_eq!(decode_wsl_output(b"/home/u/.gemini\n"), "/home/u/.gemini\n");
    }

    #[test]
    fn parses_distro_list_lines() {
        assert_eq!(
            parse_wsl_distros("\u{feff}Ubuntu-24.04\r\nDebian  \r\n\r\n"),
            vec!["Ubuntu-24.04", "Debian"]
        );
        assert!(parse_wsl_distros(" \r\n").is_empty());
    }

    #[test]
    fn builds_wsl_unc_paths_from_posix_homes() {
        assert_eq!(
            wsl_unc_path("Ubuntu-24.04", "/home/u/.codex").unwrap(),
            PathBuf::from(r"\\wsl.localhost\Ubuntu-24.04\home\u\.codex")
        );
        assert_eq!(
            wsl_unc_path("Ubuntu-24.04", "/home/u/.gemini/").unwrap(),
            PathBuf::from(r"\\wsl.localhost\Ubuntu-24.04\home\u\.gemini")
        );
        assert!(wsl_unc_path("Ubuntu", "relative/.codex").is_err());
        assert!(wsl_unc_path("", "/home/u/.codex").is_err());
    }
}
