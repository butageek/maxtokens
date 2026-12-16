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

    // `detail` is the full sentence after the provider prefix, built by the
    // constructors: API-key providers keep the exact "check the key" text,
    // Codex (a local CLI login, no key variable) gets the session-refresh text.
    #[error("{provider}: {detail}")]
    Unauthorized {
        provider: String,
        env_var: String,
        status: u16,
        detail: String,
    },

    #[error("{provider}: unexpected response: {message}")]
    Protocol { provider: String, message: String },

    #[error("{provider}: {detail}")]
    NoKey {
        provider: String,
        env_var: String,
        where_to_get_it: String,
        detail: String,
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
        use crate::model::AuthKind;
        let env_var = crate::keys::key_var(provider).unwrap_or_default();
        let where_to_get_it = crate::keys::key_source(provider);
        let detail = match provider.auth_kind() {
            AuthKind::ApiKey => format!(
                "no API key set. Set the {env_var} environment variable ({where_to_get_it}) — \
                 or add it in the MaxTokens app's Settings — \
                 on Windows: `setx {env_var} <key>`, then open a new terminal."
            ),
            AuthKind::LocalCli => match provider {
                crate::model::Provider::Antigravity => "no Antigravity CLI login found. Run the official `agy` CLI (1.5.22+) and sign in with a Google account; MaxTokens asks `agy usage --json` for quota and never reads your OAuth token."
                    .to_string(),
                _ => "no Codex CLI login found. Run `codex login` to sign in with a \
                ChatGPT account (credentials in ~/.codex/auth.json, or $CODEX_HOME/auth.json)."
                    .to_string(),
            },
        };
        Error::NoKey {
            provider: provider.id().to_string(),
            env_var: env_var.to_string(),
            where_to_get_it: where_to_get_it.to_string(),
            detail,
        }
    }

    pub fn unauthorized(provider: crate::model::Provider, status: u16) -> Error {
        use crate::model::AuthKind;
        let env_var = crate::keys::key_var(provider).unwrap_or_default();
        let detail = match provider.auth_kind() {
            AuthKind::ApiKey => format!(
                "the API key was rejected (HTTP {status}). Check the key: \
                 the {env_var} environment variable, or the key saved in the MaxTokens app."
            ),
            AuthKind::LocalCli => match provider {
                crate::model::Provider::Antigravity => format!(
                    "the Antigravity session was rejected (HTTP {status}). Open Antigravity \
                     or run `agy` to sign in again."
                ),
                _ => format!(
                    "the session token was rejected (HTTP {status}). Run a `codex` command or \
                     `codex login` to refresh your ChatGPT login."
                ),
            },
        };
        Error::Unauthorized {
            provider: provider.id().to_string(),
            env_var: env_var.to_string(),
            status,
            detail,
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

    #[test]
    fn antigravity_messages_point_at_the_local_login_not_a_key_variable() {
        let msg = Error::no_key(Provider::Antigravity).to_string();
        assert!(
            msg.starts_with("antigravity: no Antigravity CLI login found"),
            "{msg}"
        );
        assert!(msg.contains("agy usage --json"), "{msg}");
        assert!(msg.contains("1.5.22"), "{msg}");
        assert!(
            matches!(Error::no_key(Provider::Antigravity), Error::NoKey { .. }),
            "{msg}"
        );
        let msg = Error::unauthorized(Provider::Antigravity, 401).to_string();
        assert!(msg.starts_with("antigravity: "), "{msg}");
        assert!(msg.contains("session was rejected"), "{msg}");
        assert!(msg.contains("HTTP 401"), "{msg}");
        assert!(msg.contains("agy"), "{msg}");
        assert!(!msg.contains("environment variable"), "{msg}");
    }

    #[test]
    fn codex_messages_point_at_the_local_login_not_a_key_variable() {
        let msg = Error::no_key(Provider::Codex).to_string();
        assert!(msg.starts_with("codex: no Codex CLI login found"), "{msg}");
        assert!(msg.contains("~/.codex/auth.json"), "{msg}");
        assert!(msg.contains("codex login"), "{msg}");
        assert!(msg.contains("CODEX_HOME"), "{msg}");
        assert!(
            matches!(Error::no_key(Provider::Codex), Error::NoKey { .. }),
            "{msg}"
        );

        let err = Error::unauthorized(Provider::Codex, 401);
        assert!(
            matches!(err, Error::Unauthorized { status: 401, .. }),
            "{err}"
        );
        let msg = err.to_string();
        assert!(msg.starts_with("codex: "), "{msg}");
        assert!(msg.contains("session token was rejected"), "{msg}");
        assert!(msg.contains("HTTP 401"), "{msg}");
        assert!(msg.contains("codex login"), "{msg}");
        assert!(!msg.contains("environment variable"), "{msg}");
    }
}
