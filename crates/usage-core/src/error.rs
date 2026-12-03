//! The crate error type. Messages are written for the person at the terminal:
//! they name the provider, say what went wrong and, where it helps, how to fix
//! it. They never contain the API key.

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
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
        "{provider}: the API key was rejected (HTTP {status}). Check the key: \
         the {env_var} environment variable, or the key saved in the MaxTokens app."
    )]
    Unauthorized {
        provider: String,
        env_var: String,
        status: u16,
    },

    #[error("{provider}: unexpected response: {message}")]
    Protocol { provider: String, message: String },

    #[error(
        "{provider}: no API key set. Set the {env_var} environment variable ({where_to_get_it}) — \
         or add it in the MaxTokens app's Settings — \
         on Windows: `setx {env_var} <key>`, then open a new terminal."
    )]
    NoKey {
        provider: String,
        env_var: String,
        where_to_get_it: String,
    },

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

    pub fn protocol(provider: &str, message: impl Into<String>) -> Error {
        Error::Protocol {
            provider: provider.to_string(),
            message: message.into(),
        }
    }

    pub fn no_key(provider: crate::model::Provider) -> Error {
        Error::NoKey {
            provider: provider.id().to_string(),
            env_var: crate::keys::key_var(provider).to_string(),
            where_to_get_it: crate::keys::key_source(provider).to_string(),
        }
    }

    pub fn unauthorized(provider: crate::model::Provider, status: u16) -> Error {
        Error::Unauthorized {
            provider: provider.id().to_string(),
            env_var: crate::keys::key_var(provider).to_string(),
            status,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Provider;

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
        let msg = Error::no_key(Provider::Zai).to_string();
        assert!(
            msg.starts_with("zai: no API key set. Set the ZAI_API_KEY"),
            "{msg}"
        );
        let msg = Error::unauthorized(Provider::OpenCodeGo, 403).to_string();
        assert!(
            msg.contains("HTTP 403") && msg.contains("OPENCODE_GO_API_KEY"),
            "{msg}"
        );
        assert!(msg.contains("saved in the MaxTokens app"), "{msg}");
        let msg = Error::protocol("zai", "odd").to_string();
        assert!(msg.starts_with("zai: unexpected response: odd"), "{msg}");
    }
}
