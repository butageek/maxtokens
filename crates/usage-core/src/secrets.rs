//! API keys live in the OS credential store — never in a file.
//!
//! * service: `maxtokens`
//! * account: the provider id (`zai`, `zai-cn`, `opencode-go`)
//!
//! Windows Credential Manager, macOS Keychain, and on Linux the Secret
//! Service (GNOME Keyring / KWallet over D-Bus) via the `keyring` crate.
//! [`MemoryStore`] backs the unit tests and headless environments.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{Error, Result};

pub const SERVICE: &str = "maxtokens";

pub trait SecretStore: Send + Sync {
    /// The stored key, or `None` when the provider has never logged in.
    fn get(&self, provider_id: &str) -> Result<Option<String>>;
    fn set(&self, provider_id: &str, secret: &str) -> Result<()>;
    /// Deletes the key; returns whether there was one.
    fn delete(&self, provider_id: &str) -> Result<bool>;
}

/// The real store.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringStore;

impl KeyringStore {
    fn entry(provider_id: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, provider_id).map_err(|e| Error::Keyring {
            message: e.to_string(),
        })
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, provider_id: &str) -> Result<Option<String>> {
        match Self::entry(provider_id)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(Error::Keyring {
                message: e.to_string(),
            }),
        }
    }

    fn set(&self, provider_id: &str, secret: &str) -> Result<()> {
        Self::entry(provider_id)?
            .set_password(secret)
            .map_err(|e| Error::Keyring {
                message: e.to_string(),
            })
    }

    fn delete(&self, provider_id: &str) -> Result<bool> {
        match Self::entry(provider_id)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(Error::Keyring {
                message: e.to_string(),
            }),
        }
    }
}

/// In-memory store for tests and tools.
#[derive(Debug, Default)]
pub struct MemoryStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemoryStore {
    fn get(&self, provider_id: &str) -> Result<Option<String>> {
        Ok(self.secrets.lock().unwrap().get(provider_id).cloned())
    }

    fn set(&self, provider_id: &str, secret: &str) -> Result<()> {
        self.secrets
            .lock()
            .unwrap()
            .insert(provider_id.to_string(), secret.to_string());
        Ok(())
    }

    fn delete(&self, provider_id: &str) -> Result<bool> {
        Ok(self.secrets.lock().unwrap().remove(provider_id).is_some())
    }
}

/// Validates a key typed or pasted into `maxtokens login`: non-empty, no
/// inner whitespace, no control characters. Returns the trimmed key.
pub fn clean_key(input: &str) -> Result<&str> {
    let key = input.trim();
    if key.is_empty() {
        return Err(Error::Other("the key is empty".into()));
    }
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Other(
            "the key contains whitespace or control characters".into(),
        ));
    }
    Ok(key)
}

/// A store that refuses everything — for tests of the failure path.
#[derive(Debug, Default)]
pub struct BrokenStore(pub &'static str);

impl SecretStore for BrokenStore {
    fn get(&self, _provider_id: &str) -> Result<Option<String>> {
        Err(Error::Keyring {
            message: self.0.to_string(),
        })
    }
    fn set(&self, _provider_id: &str, _secret: &str) -> Result<()> {
        Err(Error::Keyring {
            message: self.0.to_string(),
        })
    }
    fn delete(&self, _provider_id: &str) -> Result<bool> {
        Err(Error::Keyring {
            message: self.0.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trip() {
        let store = MemoryStore::default();
        assert_eq!(store.get("zai").unwrap(), None);
        store.set("zai", "sk-1").unwrap();
        assert_eq!(store.get("zai").unwrap().as_deref(), Some("sk-1"));
        assert!(store.delete("zai").unwrap());
        assert!(!store.delete("zai").unwrap());
    }

    #[test]
    fn broken_store_reports_the_store_not_the_provider() {
        let store = BrokenStore("no dbus");
        let err = store.get("zai").unwrap_err();
        assert!(matches!(err, Error::Keyring { .. }), "{err}");
        assert!(err.to_string().contains("no dbus"));
    }

    #[test]
    fn clean_key_rejects_unusable_input() {
        assert_eq!(clean_key("  sk-abc\n").unwrap(), "sk-abc");
        assert!(clean_key("").is_err());
        assert!(clean_key("   \n").is_err());
        assert!(clean_key("sk abc").is_err());
        assert!(clean_key("sk\u{7f}").is_err());
    }

    /// Talks to the real OS credential store. Run on a machine that has one:
    /// `cargo test -p usage-core keyring_round_trip -- --ignored`
    #[test]
    #[ignore = "needs a real credential store (Windows Credential Manager / Keychain / Secret Service)"]
    fn keyring_round_trip() {
        let store = KeyringStore;
        let account = "maxtokens-test-account";
        assert_eq!(store.get(account).unwrap(), None);
        store.set(account, "sk-test").unwrap();
        assert_eq!(store.get(account).unwrap().as_deref(), Some("sk-test"));
        assert!(store.delete(account).unwrap());
        assert_eq!(store.get(account).unwrap(), None);
    }
}
