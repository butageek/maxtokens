//! API keys: the environment variables every face of MaxTokens reads, and the
//! base URL overrides. No config file, no key on the command line.
//!
//! | Provider | Variable | Base URL override |
//! |---|---|---|
//! | `opencode-go` | `OPENCODE_GO_API_KEY` | — |
//! | `zai` (api.z.ai) | `ZAI_API_KEY` | `ZAI_API_BASE` |
//! | `codex` | — (Codex CLI login in `~/.codex/auth.json`) | `CODEX_API_BASE` |
//! | `antigravity` | — (official `agy usage --json`; login in `~/.gemini`) | — |
//!
//! The CLI reads the environment only. The tray app also offers a settings
//! view that saves keys in the OS credential store ([`crate::keystore`]); an
//! environment variable still wins when it is set.
//!
//! Windows: `setx ZAI_API_KEY <key>` (then open a new terminal) or set it for
//! one session with `$env:ZAI_API_KEY = "<key>"` in PowerShell.

use crate::model::Provider;

/// Environment variable holding the provider's API key. `None` for
/// providers authenticated by a local login (Codex, Antigravity): there is
/// no key variable to set.
pub fn key_var(provider: Provider) -> Option<&'static str> {
    match provider {
        Provider::OpenCodeGo => Some("OPENCODE_GO_API_KEY"),
        Provider::Zai => Some("ZAI_API_KEY"),
        Provider::Codex | Provider::Antigravity => None,
    }
}

/// Optional base URL override (`None` for providers without one).
pub fn base_url_var(provider: Provider) -> Option<&'static str> {
    match provider {
        Provider::Zai => Some("ZAI_API_BASE"),
        Provider::Codex => Some("CODEX_API_BASE"),
        _ => None,
    }
}

/// The key for `provider` from the environment, trimmed; `None` when unset or
/// empty. Empty counts as unset, so `ZAI_API_KEY= ` does not shadow a saved
/// key.
pub fn from_env(provider: Provider) -> Option<String> {
    let raw = std::env::var(key_var(provider)?).ok()?;
    let key = raw.trim();
    (!key.is_empty()).then(|| key.to_string())
}

/// Base URL override from the environment, trailing slashes trimmed.
pub fn base_url_from_env(provider: Provider) -> Option<String> {
    let var = base_url_var(provider)?;
    let raw = std::env::var(var).ok()?;
    let url = raw.trim().trim_end_matches('/');
    (!url.is_empty()).then(|| url.to_string())
}

/// Where to get a key, for help text and the settings view.
pub fn key_source(provider: Provider) -> &'static str {
    match provider {
        Provider::OpenCodeGo => "OpenCode Console → API keys (the same key you use for Go)",
        Provider::Zai => "z.ai console → API keys (international site)",
        Provider::Codex => {
            "Codex CLI (`codex login` → ~/.codex/auth.json, or $CODEX_HOME/auth.json)"
        }
        Provider::Antigravity => {
            "Antigravity CLI (`agy usage --json`, 1.5.22+) — the login lives in ~/.gemini"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_api_key_provider_has_a_key_variable() {
        let vars: Vec<Option<&str>> = Provider::ALL.iter().map(|p| key_var(*p)).collect();
        assert_eq!(
            vars,
            [Some("OPENCODE_GO_API_KEY"), Some("ZAI_API_KEY"), None, None]
        );
        for p in [Provider::OpenCodeGo, Provider::Zai] {
            assert!(key_source(p).contains("API keys"), "{}", key_source(p));
        }
        // Codex has no key variable: its login comes from the Codex CLI.
        assert!(key_source(Provider::Codex).contains("codex login"));
        assert!(key_source(Provider::Codex).contains("CODEX_HOME"));
        assert!(key_source(Provider::Antigravity).contains("Antigravity"));
        assert_eq!(from_env(Provider::Codex), None);
        assert_eq!(from_env(Provider::Antigravity), None);
        assert_eq!(base_url_var(Provider::Zai), Some("ZAI_API_BASE"));
        assert_eq!(base_url_var(Provider::Codex), Some("CODEX_API_BASE"));
        assert_eq!(
            base_url_var(Provider::Antigravity),
            None,
            "Antigravity quota comes only from the official CLI"
        );
        assert_eq!(base_url_var(Provider::OpenCodeGo), None);
    }
}
