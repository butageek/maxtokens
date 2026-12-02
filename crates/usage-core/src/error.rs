//! The crate error type. Messages are written for the person at the terminal:
//! they name the provider, say what went wrong and, where it helps, how to fix
//! it. They never contain the API key.

use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", display_config(.path, .message))]
    Config { path: PathBuf, message: String },

    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{provider}: request to {url} failed: {message}")]
    Transport {
        provider: String,
        url: String,
        message: String,
    },

    #[error("{provider}: HTTP {status} from {url}: {body}")]
    Http {
        provider: String,
        url: String,
        status: u16,
        body: String,
    },

    #[error(
        "{provider}: the API key was rejected (HTTP {status}). \
         Run `maxtokens login {provider}` to store a valid key."
    )]
    Unauthorized { provider: String, status: u16 },

    #[error("{provider}: unexpected response: {message}")]
    Protocol { provider: String, message: String },

    #[error(
        "{provider}: no API key stored. Run `maxtokens login {provider}` — it reads the key from \
         stdin and keeps it in the OS credential store (never in a file)."
    )]
    NoKey { provider: String },

    #[error(
        "the OS credential store is unavailable: {message}. \
         (Windows Credential Manager / macOS Keychain / a Secret Service on Linux)"
    )]
    Keyring { message: String },

    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Error {
        Error::Io {
            context: context.into(),
            source,
        }
    }

    pub fn config(path: impl Into<PathBuf>, message: impl Into<String>) -> Error {
        Error::Config {
            path: path.into(),
            message: message.into(),
        }
    }

    pub fn protocol(provider: &str, message: impl Into<String>) -> Error {
        Error::Protocol {
            provider: provider.to_string(),
            message: message.into(),
        }
    }

    pub fn no_key(provider: &str) -> Error {
        Error::NoKey {
            provider: provider.to_string(),
        }
    }

    /// Shortens a response body for error messages (providers can return pages).
    pub fn snippet(body: &str) -> String {
        const MAX: usize = 200;
        let trimmed = body.trim();
        if trimmed.chars().count() <= MAX {
            trimmed.to_string()
        } else {
            let cut: String = trimmed.chars().take(MAX).collect();
            format!("{cut}…")
        }
    }
}

/// `config file <path>: <message>`, or `config: <message>` when the path is
/// not known yet (parsed from a string).
fn display_config(path: &std::path::Path, message: &str) -> String {
    if path.as_os_str().is_empty() {
        format!("config: {message}")
    } else {
        format!("config file {}: {message}", path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_errors_name_the_file_only_when_known() {
        let e = Error::config(PathBuf::from("/x/config.toml"), "bad");
        assert_eq!(e.to_string(), "config file /x/config.toml: bad");
        let e = Error::config(PathBuf::new(), "bad");
        assert_eq!(e.to_string(), "config: bad");
    }

    #[test]
    fn snippet_truncates_on_a_char_boundary() {
        assert_eq!(Error::snippet("  ok  "), "ok");
        let long = "é".repeat(300);
        let s = Error::snippet(&long);
        assert_eq!(s.chars().count(), 201);
        assert!(s.ends_with('…'));
    }

    #[test]
    fn messages_name_the_provider_and_the_fix() {
        let e = Error::no_key("zai");
        let msg = e.to_string();
        assert!(
            msg.contains("zai") && msg.contains("maxtokens login zai"),
            "{msg}"
        );
        let e = Error::Unauthorized {
            provider: "opencode-go".into(),
            status: 403,
        };
        assert!(e.to_string().contains("HTTP 403"));
    }
}
