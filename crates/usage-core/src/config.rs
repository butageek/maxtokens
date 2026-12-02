//! `config.toml` — provider list and poll intervals. Keys never live here;
//! see [`crate::secrets`].
//!
//! Location: `<dirs::config_dir()>/maxtokens/config.toml`
//! (Windows `%APPDATA%\maxtokens\config.toml`, Linux `~/.config/maxtokens/config.toml`,
//! macOS `~/Library/Application Support/maxtokens/config.toml`).
//!
//! ```toml
//! # Poll interval when a provider has none of its own (seconds, ≥ 10).
//! interval_secs = 300
//!
//! [[providers]]
//! id = "zai"            # zai | zai-cn | opencode-go
//! # interval_secs = 60  # per-provider override
//! # base_url = "https://api.z.ai"  # for tests/proxies; defaults to the official host
//! ```

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::{Provider, UnknownProvider, DEFAULT_INTERVAL_SECS, MIN_INTERVAL_SECS};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Default poll interval in seconds for providers without their own.
    pub interval_secs: Option<u64>,
    /// The providers to query, in display order. Empty = nothing configured.
    pub providers: Vec<ProviderConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    /// `zai`, `zai-cn` or `opencode-go`.
    pub id: String,
    /// Poll interval in seconds for this provider.
    #[serde(default)]
    pub interval_secs: Option<u64>,
    /// Override the API host (tests, proxies). Must be http(s).
    #[serde(default)]
    pub base_url: Option<String>,
}

impl ProviderConfig {
    pub fn new(id: &str) -> ProviderConfig {
        ProviderConfig {
            id: id.to_string(),
            interval_secs: None,
            base_url: None,
        }
    }

    pub fn with_interval(mut self, secs: u64) -> ProviderConfig {
        self.interval_secs = Some(secs);
        self
    }

    pub fn with_base_url(mut self, url: &str) -> ProviderConfig {
        self.base_url = Some(url.to_string());
        self
    }

    pub fn provider(&self) -> Result<Provider> {
        Provider::from_id(&self.id).ok_or_else(|| Error::Config {
            path: PathBuf::new(),
            message: UnknownProvider(self.id.clone()).to_string(),
        })
    }
}

impl Config {
    /// The default config path (see module docs).
    pub fn default_path() -> Result<PathBuf> {
        let base = dirs::config_dir().ok_or_else(|| {
            Error::Other(
                "cannot find the platform config directory (dirs::config_dir is None)".into(),
            )
        })?;
        Ok(base.join("maxtokens").join("config.toml"))
    }

    /// Loads the file, or returns the empty config when it does not exist.
    pub fn load(path: &Path) -> Result<Config> {
        match std::fs::read_to_string(path) {
            Ok(text) => Config::load_str(&text).map_err(|e| with_path(e, path)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(Error::io(format!("reading {}", path.display()), e)),
        }
    }

    pub fn load_str(text: &str) -> Result<Config> {
        let config: Config = toml::from_str(text)
            .map_err(|e| Error::config(PathBuf::new(), format!("invalid TOML: {e}")))?;
        config.validate()?;
        Ok(config)
    }

    /// Writes the file (creating parent directories) with a short header
    /// reminding that keys do not belong here.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::io(format!("creating {}", parent.display()), e))?;
        }
        std::fs::write(path, self.to_toml())
            .map_err(|e| Error::io(format!("writing {}", path.display()), e))
    }

    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        out.push_str(
            "# MaxTokens configuration. API keys are NOT stored here — they live in the\n",
        );
        out.push_str("# OS credential store (see `maxtokens login <provider>`).\n");
        out.push_str("# Docs: AGENTS.md in the repository.\n\n");
        if let Some(secs) = self.interval_secs {
            let _ = writeln!(out, "interval_secs = {secs}\n");
        }
        for provider in &self.providers {
            let _ = writeln!(out, "[[providers]]");
            let _ = writeln!(out, "id = \"{}\"", provider.id);
            if let Some(secs) = provider.interval_secs {
                let _ = writeln!(out, "interval_secs = {secs}");
            }
            if let Some(url) = &provider.base_url {
                let _ = writeln!(out, "base_url = {}", toml_string(url));
            }
            out.push('\n');
        }
        out
    }

    pub fn validate(&self) -> Result<()> {
        for secs in self
            .interval_secs
            .into_iter()
            .chain(self.providers.iter().filter_map(|p| p.interval_secs))
        {
            if secs < MIN_INTERVAL_SECS {
                return Err(Error::config(
                    PathBuf::new(),
                    format!("interval_secs must be at least {MIN_INTERVAL_SECS} (got {secs})"),
                ));
            }
        }
        for provider in &self.providers {
            provider.provider()?;
            if let Some(url) = &provider.base_url {
                validate_base_url(url)?;
            }
        }
        Ok(())
    }

    /// Effective interval for a provider: its own, else the file default,
    /// else [`DEFAULT_INTERVAL_SECS`].
    pub fn interval_for(&self, provider: Provider) -> Duration {
        let secs = self
            .providers
            .iter()
            .find(|p| p.id == provider.id())
            .and_then(|p| p.interval_secs)
            .or(self.interval_secs)
            .unwrap_or(DEFAULT_INTERVAL_SECS)
            .max(MIN_INTERVAL_SECS);
        Duration::from_secs(secs)
    }

    /// `base_url` override for a provider, trailing slashes trimmed.
    pub fn base_url_for(&self, provider: Provider) -> Option<&str> {
        self.providers
            .iter()
            .find(|p| p.id == provider.id())
            .and_then(|p| p.base_url.as_deref())
            .map(|s| s.trim_end_matches('/'))
    }

    /// Adds the provider if missing; returns whether the config changed.
    pub fn ensure_provider(&mut self, provider: Provider) -> bool {
        if self.providers.iter().any(|p| p.id == provider.id()) {
            false
        } else {
            self.providers.push(ProviderConfig::new(provider.id()));
            true
        }
    }

    /// Removes the provider; returns whether the config changed.
    pub fn remove_provider(&mut self, provider: Provider) -> bool {
        let before = self.providers.len();
        self.providers.retain(|p| p.id != provider.id());
        self.providers.len() != before
    }

    pub fn is_configured(&self, provider: Provider) -> bool {
        self.providers.iter().any(|p| p.id == provider.id())
    }
}

fn validate_base_url(url: &str) -> Result<()> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) || url.contains(' ') {
        return Err(Error::config(
            PathBuf::new(),
            format!("base_url must be an http(s) URL (got {url:?})"),
        ));
    }
    Ok(())
}

/// A basic TOML string literal (escapes `\` and `"`).
fn toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn with_path(error: Error, path: &Path) -> Error {
    match error {
        Error::Config { message, .. } => Error::Config {
            path: path.to_path_buf(),
            message,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config> {
        Config::load_str(text)
    }

    #[test]
    fn empty_and_missing_files_mean_nothing_configured() {
        assert_eq!(parse("").unwrap(), Config::default());
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nested").join("config.toml");
        assert_eq!(Config::load(&missing).unwrap(), Config::default());
    }

    #[test]
    fn full_file_round_trips() {
        let text = r#"
# comment
interval_secs = 120

[[providers]]
id = "zai"
interval_secs = 60
base_url = "https://proxy.example/"

[[providers]]
id = "opencode-go"
"#;
        let config = parse(text).unwrap();
        assert_eq!(config.interval_secs, Some(120));
        assert_eq!(config.providers.len(), 2);
        assert_eq!(
            config.providers[0].base_url.as_deref(),
            Some("https://proxy.example/")
        );
        assert_eq!(config.providers[1], ProviderConfig::new("opencode-go"));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("config.toml");
        config.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(back, config);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("API keys are NOT stored here"));
        assert_eq!(config.to_toml(), text, "save writes exactly to_toml()");
    }

    #[test]
    fn intervals_resolve_from_provider_then_file_then_default() {
        let config =
            parse("interval_secs = 120\n[[providers]]\nid = \"zai\"\ninterval_secs = 60\n")
                .unwrap();
        assert_eq!(config.interval_for(Provider::Zai), Duration::from_secs(60));
        assert_eq!(
            config.interval_for(Provider::ZaiCn),
            Duration::from_secs(120)
        );
        assert_eq!(
            Config::default().interval_for(Provider::OpenCodeGo),
            Duration::from_secs(DEFAULT_INTERVAL_SECS)
        );
        assert_eq!(config.base_url_for(Provider::Zai), None);
        // Configs built in code (not loaded from a file) are clamped rather than rejected.
        let clamped = Config {
            interval_secs: Some(1),
            providers: vec![ProviderConfig::new("zai").with_interval(1)],
        };
        assert_eq!(
            clamped.interval_for(Provider::Zai),
            Duration::from_secs(MIN_INTERVAL_SECS)
        );
    }

    #[test]
    fn bad_files_are_rejected_with_the_reason() {
        let cases = [
            ("interval_secs = 1\n", "at least"),
            (
                "[[providers]]\nid = \"zai\"\ninterval_secs = 2\n",
                "at least",
            ),
            (
                "[[providers]]\nid = \"cursor\"\n",
                "unknown provider `cursor`",
            ),
            (
                "[[providers]]\nid = \"zai\"\nbase_url = \"ftp://x\"\n",
                "http(s) URL",
            ),
            ("interval_sec = 5\n", "invalid TOML"),
            ("[[providers]]\nid = \"zai\"\nfoo = 1\n", "invalid TOML"),
        ];
        for (text, expect) in cases {
            let err = parse(text).unwrap_err();
            assert!(err.to_string().contains(expect), "{text:?} → {err}");
        }
    }

    #[test]
    fn ensure_and_remove() {
        let mut config = Config::default();
        assert!(config.ensure_provider(Provider::Zai));
        assert!(!config.ensure_provider(Provider::Zai));
        assert!(config.is_configured(Provider::Zai));
        assert!(config.remove_provider(Provider::Zai));
        assert!(!config.remove_provider(Provider::Zai));
        assert_eq!(config, Config::default());
    }

    #[test]
    fn toml_strings_are_quoted_and_escaped() {
        assert_eq!(toml_string("https://x.example/"), "\"https://x.example/\"");
        assert_eq!(toml_string("a\\b\"c"), "\"a\\\\b\\\"c\"");
        assert_eq!(toml_string("a\nb"), "\"a\\u000Ab\"");
    }

    #[test]
    fn default_path_is_under_the_config_dir() {
        let path = Config::default_path().unwrap();
        assert!(
            path.ends_with(Path::new("maxtokens").join("config.toml")),
            "{}",
            path.display()
        );
    }
}
