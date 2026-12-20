//! Saved API keys: the [`KeyStore`] trait the tray app's key storage
//! implements, the environment-first resolution the app uses, and an
//! in-memory store for tests.
//!
//! The real store — Windows Credential Manager through the `keyring` crate —
//! is [`CredentialStore`], behind the `keyring` feature that only the tray app
//! enables (`src-tauri`); the CLI keeps reading the environment only
//! ([`crate::keys`]). Resolution order for the app: the `*_API_KEY`
//! environment variable first (it wins; the settings view then shows the field
//! as "set via environment" and disables it), then the store.
//!
//! Keys are never logged: nothing here derives `Debug` on a value that holds
//! one, and errors carry the provider id, not the key.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;

use crate::error::{Error, Result};
use crate::keys;
use crate::model::{AuthKind, Provider};

/// Service name under which keys are filed in the OS credential store; the
/// account is the provider id (`maxtokens` / `zai`, `maxtokens` / `opencode-go`).
pub const SERVICE: &str = "maxtokens";

/// Longest key accepted anywhere (the Windows credential blob holds ~2.5 KB;
/// real keys are a few dozen characters).
pub const MAX_KEY_LEN: usize = 1024;

/// Where the tray app keeps keys between launches.
pub trait KeyStore: Send + Sync {
    /// The saved key for `provider`, or `None` when none is saved.
    fn get(&self, provider: Provider) -> Result<Option<String>>;
    /// Saves (or replaces) the key for `provider`.
    fn set(&self, provider: Provider, key: &str) -> Result<()>;
    /// Removes the saved key; removing none is not an error.
    fn delete(&self, provider: Provider) -> Result<()>;
    /// Human name for the settings view ("Windows Credential Manager").
    fn description(&self) -> &'static str;
}

/// The key the app uses for a provider, and where it came from.
///
/// Deliberately not `Debug`: a printed value would show the key.
pub struct ResolvedKey {
    pub key: String,
    pub source: KeySource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeySource {
    /// The `*_API_KEY` environment variable.
    Environment,
    /// The OS credential store.
    Store,
}

/// Environment first, then the store (AGENTS.md "Keys").
pub fn resolve(provider: Provider, store: &dyn KeyStore) -> Result<Option<ResolvedKey>> {
    resolve_with(provider, store, keys::from_env)
}

/// [`resolve`] over an explicit environment lookup (tests; no environment
/// access).
pub fn resolve_with(
    provider: Provider,
    store: &dyn KeyStore,
    env: impl Fn(Provider) -> Option<String>,
) -> Result<Option<ResolvedKey>> {
    // A local-CLI provider (Codex) has no key to resolve: its credential is
    // the Codex CLI's `auth.json`, which the adapter reads itself.
    if provider.auth_kind() == AuthKind::LocalCli {
        return Ok(None);
    }
    if let Some(key) = env(provider) {
        return Ok(Some(ResolvedKey {
            key,
            source: KeySource::Environment,
        }));
    }
    Ok(store.get(provider)?.map(|key| ResolvedKey {
        key,
        source: KeySource::Store,
    }))
}

/// What the settings view shows for a provider — never the key itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyInfo {
    pub provider: Provider,
    /// Display name ("z.ai GLM Coding Plan").
    pub name: &'static str,
    /// Environment variable that would override a saved key (`None` for
    /// local-CLI providers such as Codex).
    pub key_var: Option<&'static str>,
    /// How the credential is obtained (`ApiKey` vs a local CLI login).
    pub auth_kind: AuthKind,
    /// Where to get a key ("z.ai console → API keys").
    pub hint: &'static str,
    /// The environment variable is set: it wins over any saved key.
    pub from_env: bool,
    /// A key is saved in the store (shadowed while `from_env` is true).
    pub stored: bool,
    /// Local login discovery found a candidate. Only agy can confirm an
    /// Antigravity login by successfully returning usage.
    pub local_ready: bool,
}

/// [`KeyInfo`] for every provider, in catalog order.
pub fn infos(store: &dyn KeyStore) -> Result<Vec<KeyInfo>> {
    let codex_home = crate::providers::codex::resolve_home();
    let antigravity_home = crate::providers::antigravity::resolve_home();
    infos_with_local(store, keys::from_env, |p| match p {
        Provider::Codex => codex_home
            .as_deref()
            .is_some_and(crate::providers::codex::has_local_login),
        Provider::Antigravity => antigravity_home
            .as_deref()
            .is_some_and(crate::providers::antigravity::has_local_login),
        _ => false,
    })
}

/// [`infos`] over an explicit environment lookup (tests; pure — it never
/// touches the host filesystem, so `local_ready` is `false`).
pub fn infos_with(
    store: &dyn KeyStore,
    env: impl Fn(Provider) -> Option<String>,
) -> Result<Vec<KeyInfo>> {
    infos_with_local(store, env, |_| false)
}

/// [`infos`] over explicit environment and local-login lookups (the app
/// passes `codex::has_local_login` over the host's Codex home).
pub fn infos_with_local(
    store: &dyn KeyStore,
    env: impl Fn(Provider) -> Option<String>,
    local_check: impl Fn(Provider) -> bool,
) -> Result<Vec<KeyInfo>> {
    Provider::ALL
        .iter()
        .map(|p| {
            Ok(KeyInfo {
                provider: *p,
                name: p.display_name(),
                key_var: keys::key_var(*p),
                auth_kind: p.auth_kind(),
                hint: keys::key_source(*p),
                from_env: env(*p).is_some(),
                stored: p.auth_kind() == AuthKind::ApiKey && store.get(*p)?.is_some(),
                local_ready: p.auth_kind() == AuthKind::LocalCli && local_check(*p),
            })
        })
        .collect()
}

/// Trims a pasted key and refuses what cannot be one: empty, whitespace or
/// control characters inside, absurdly long.
pub fn validate(raw: &str) -> Result<String> {
    let key = raw.trim();
    if key.is_empty() {
        return Err(Error::Other("the key is empty".into()));
    }
    if key.chars().count() > MAX_KEY_LEN {
        return Err(Error::Other(format!(
            "the key is too long (over {MAX_KEY_LEN} characters)"
        )));
    }
    if key.chars().any(char::is_whitespace) {
        return Err(Error::Other(
            "the key contains whitespace — paste it again".into(),
        ));
    }
    if key.chars().any(char::is_control) {
        return Err(Error::Other(
            "the key contains control characters — paste it again".into(),
        ));
    }
    Ok(key.to_string())
}

/// A [`KeyStore`] in memory: tests, and the app when no real store is wanted.
#[derive(Default)]
pub struct MemoryStore {
    keys: Mutex<HashMap<Provider, String>>,
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// A store that already holds these keys.
    pub fn with(keys: &[(Provider, &str)]) -> MemoryStore {
        let store = MemoryStore::new();
        for (provider, key) in keys {
            store
                .set(*provider, key)
                .expect("in-memory set cannot fail");
        }
        store
    }
}

impl KeyStore for MemoryStore {
    fn get(&self, provider: Provider) -> Result<Option<String>> {
        Ok(self
            .keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&provider)
            .cloned())
    }

    fn set(&self, provider: Provider, key: &str) -> Result<()> {
        self.keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(provider, key.to_string());
        Ok(())
    }

    fn delete(&self, provider: Provider) -> Result<()> {
        self.keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&provider);
        Ok(())
    }

    fn description(&self) -> &'static str {
        "memory"
    }
}

/// The OS credential store through the `keyring` crate: Windows Credential
/// Manager (`keyring` feature; the tray app's store).
#[cfg(feature = "keyring")]
#[derive(Debug, Default, Clone, Copy)]
pub struct CredentialStore;

#[cfg(feature = "keyring")]
impl KeyStore for CredentialStore {
    fn get(&self, provider: Provider) -> Result<Option<String>> {
        match entry(provider)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(store_error("read", provider, &e)),
        }
    }

    fn set(&self, provider: Provider, key: &str) -> Result<()> {
        entry(provider)?
            .set_password(key)
            .map_err(|e| store_error("save", provider, &e))
    }

    fn delete(&self, provider: Provider) -> Result<()> {
        match entry(provider)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(store_error("remove", provider, &e)),
        }
    }

    fn description(&self) -> &'static str {
        if cfg!(target_os = "windows") {
            "Windows Credential Manager"
        } else if cfg!(target_os = "macos") {
            "Keychain"
        } else {
            "Secret Service"
        }
    }
}

#[cfg(feature = "keyring")]
fn entry(provider: Provider) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, provider.id())
        .map_err(|e| Error::Other(format!("the credential store is unavailable: {e}")))
}

#[cfg(feature = "keyring")]
fn store_error(action: &str, provider: Provider, e: &keyring::Error) -> Error {
    Error::Other(format!(
        "cannot {action} the key for {} in the credential store: {e}",
        provider.id()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: Provider) -> Option<String> {
        None
    }

    #[test]
    fn memory_store_round_trips_and_deletes() {
        let store = MemoryStore::new();
        assert_eq!(store.get(Provider::Zai).unwrap(), None);
        store.set(Provider::Zai, "k").unwrap();
        assert_eq!(store.get(Provider::Zai).unwrap().as_deref(), Some("k"));
        assert_eq!(store.get(Provider::OpenCodeGo).unwrap(), None);
        store.set(Provider::Zai, "k2").unwrap();
        assert_eq!(store.get(Provider::Zai).unwrap().as_deref(), Some("k2"));
        store.delete(Provider::Zai).unwrap();
        store.delete(Provider::Zai).unwrap();
        assert_eq!(store.get(Provider::Zai).unwrap(), None);
        assert_eq!(
            MemoryStore::with(&[(Provider::OpenCodeGo, "go")])
                .get(Provider::OpenCodeGo)
                .unwrap()
                .as_deref(),
            Some("go")
        );
    }

    #[test]
    fn environment_wins_over_the_store() {
        let store = MemoryStore::with(&[(Provider::Zai, "saved"), (Provider::OpenCodeGo, "go")]);
        let env = |p: Provider| (p == Provider::Zai).then(|| "from-env".to_string());
        let zai = resolve_with(Provider::Zai, &store, env).unwrap().unwrap();
        assert_eq!(
            (zai.key.as_str(), zai.source),
            ("from-env", KeySource::Environment)
        );
        let go = resolve_with(Provider::OpenCodeGo, &store, env)
            .unwrap()
            .unwrap();
        assert_eq!((go.key.as_str(), go.source), ("go", KeySource::Store));
        assert!(
            resolve_with(Provider::OpenCodeGo, &MemoryStore::new(), no_env)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn infos_never_carry_the_key() {
        let store = MemoryStore::with(&[(Provider::Zai, "secret-value")]);
        let env = |p: Provider| (p == Provider::OpenCodeGo).then(|| "env-value".to_string());
        let infos = infos_with(&store, env).unwrap();
        assert_eq!(infos.len(), 4);
        assert_eq!(infos[0].key_var, Some("OPENCODE_GO_API_KEY"));
        assert_eq!(infos[1].key_var, Some("ZAI_API_KEY"));
        assert_eq!(infos[1].name, "z.ai GLM Coding Plan");
        assert!(infos[0].hint.contains("API keys"), "{infos:?}");
        assert!(infos[0].from_env && !infos[0].stored, "{infos:?}");
        assert!(!infos[1].from_env && infos[1].stored, "{infos:?}");
        // Codex: no key variable, and the pure `infos_with` never touches
        // the filesystem, so it cannot claim a local login.
        let codex = &infos[2];
        assert_eq!(codex.provider, Provider::Codex);
        assert_eq!(codex.key_var, None);
        assert_eq!(codex.auth_kind, AuthKind::LocalCli);
        assert!(
            !codex.from_env && !codex.stored && !codex.local_ready,
            "{infos:?}"
        );
        let antigravity = &infos[3];
        assert_eq!(antigravity.provider, Provider::Antigravity);
        assert_eq!(antigravity.key_var, None);
        assert_eq!(antigravity.auth_kind, AuthKind::LocalCli);
        assert!(
            !antigravity.from_env && !antigravity.stored && !antigravity.local_ready,
            "{infos:?}"
        );
        let json = serde_json::to_string(&infos).unwrap();
        assert!(
            json.contains("\"stored\":true") && json.contains("\"from_env\":true"),
            "{json}"
        );
        assert!(json.contains("\"local_ready\":false"), "{json}");
        assert!(
            !json.contains("secret-value") && !json.contains("env-value"),
            "{json}"
        );
    }

    #[test]
    fn infos_with_local_reports_local_logins_and_codex_has_no_resolvable_key() {
        let store = MemoryStore::with(&[
            (Provider::Codex, "not-a-key-path"),
            (Provider::Antigravity, "not-a-key-path"),
        ]);
        let infos = infos_with_local(&store, no_env, |p| {
            p == Provider::Codex || p == Provider::Antigravity
        })
        .unwrap();
        assert!(infos[2].local_ready, "{infos:?}");
        assert!(infos[3].local_ready, "{infos:?}");
        assert!(!infos[2].stored, "Codex never stores a key: {infos:?}");
        assert!(
            !infos[3].stored,
            "Antigravity never stores a key: {infos:?}"
        );
        assert!(!infos[0].local_ready && !infos[1].local_ready, "{infos:?}");
        // Even a stored value is never resolved as a local-CLI key.
        for provider in [Provider::Codex, Provider::Antigravity] {
            assert!(resolve_with(provider, &store, no_env).unwrap().is_none());
        }
    }

    #[test]
    fn validate_trims_and_refuses_what_is_not_a_key() {
        assert_eq!(validate("  sk-abc\n").unwrap(), "sk-abc");
        assert_eq!(validate("sk.abc_def-123").unwrap(), "sk.abc_def-123");
        assert!(validate("").is_err());
        assert!(validate("   \n").is_err());
        assert!(validate("sk abc").is_err(), "whitespace inside");
        assert!(validate("sk\u{7f}abc").is_err(), "control character");
        assert!(validate(&"k".repeat(MAX_KEY_LEN + 1)).is_err());
        assert!(validate(&"k".repeat(MAX_KEY_LEN)).is_ok());
        // The reason never repeats the key.
        let err = validate("sk abc").unwrap_err().to_string();
        assert!(!err.contains("sk"), "{err}");
    }
}
