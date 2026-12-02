//! The adapter trait every provider implements.

use std::time::Duration;

use chrono::Utc;

use crate::error::Result;
use crate::model::{Provider as ProviderKind, QuotaWindow, Usage};

/// One quota provider. Implementations hold their key and transport, so
/// `usage()` takes no arguments and the trait is object-safe (`Box<dyn Provider>`).
pub trait Provider: Send + Sync {
    /// Stable provider id (`"zai"`, `"zai-cn"`, `"opencode-go"`).
    fn id(&self) -> &str;

    /// Fetch the current quota windows. Errors carry the provider id and a
    /// hint; they never include the key.
    fn usage(&self) -> Result<Vec<QuotaWindow>>;

    /// The plan tier if the last fetch reported one (z.ai sends `level`).
    fn plan(&self) -> Option<String> {
        None
    }

    /// One full reading: the windows plus `fetched_at` stamped now, or the
    /// error when the fetch failed.
    fn read(&self, interval: Duration) -> Usage {
        let provider =
            ProviderKind::from_id(self.id()).expect("adapter returns a known provider id");
        let mut usage = Usage::empty(provider, interval);
        match self.usage() {
            Ok(windows) => {
                usage.fetched_at = Some(Utc::now());
                usage.windows = windows;
                usage.plan = self.plan();
            }
            Err(e) => usage.error = Some(e.to_string()),
        }
        usage
    }
}

/// An adapter slot whose key is not set. It never touches the network;
/// every read fails with the "set <VAR>" hint so the table,
/// the tray and the JSON all say the same thing.
pub struct Unconfigured {
    provider: ProviderKind,
}

impl Unconfigured {
    pub fn new(provider: ProviderKind) -> Unconfigured {
        Unconfigured { provider }
    }
}

impl Provider for Unconfigured {
    fn id(&self) -> &str {
        self.provider.id()
    }

    fn usage(&self) -> Result<Vec<QuotaWindow>> {
        Err(crate::error::Error::no_key(self.provider))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Provider as ProviderKind, Scope, WindowStatus};
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Fake {
        calls: AtomicU32,
    }

    impl Provider for Fake {
        fn id(&self) -> &str {
            "zai"
        }
        fn usage(&self) -> Result<Vec<QuotaWindow>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(vec![QuotaWindow::new(
                "five-hour",
                "5-hour",
                10.0,
                Scope::Shared,
            )
            .status(WindowStatus::Ok)])
        }
    }

    #[test]
    fn read_stamps_fetched_at_and_keeps_the_interval() {
        let fake = Fake {
            calls: AtomicU32::new(0),
        };
        let u = fake.read(Duration::from_secs(42));
        assert_eq!(u.provider, ProviderKind::Zai);
        assert_eq!(u.name, "z.ai GLM Coding Plan");
        assert!(u.fetched_at.is_some());
        assert!(u.error.is_none());
        assert_eq!(u.windows.len(), 1);
        assert_eq!(u.interval_secs, 42);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn unconfigured_never_fetches() {
        let u = Unconfigured::new(ProviderKind::OpenCodeGo).read(Duration::from_secs(10));
        assert_eq!(u.provider_id(), "opencode-go");
        assert!(u.windows.is_empty());
        assert!(u.fetched_at.is_none());
        let err = u.error.unwrap();
        assert!(
            err.contains("Set the OPENCODE_GO_API_KEY environment variable"),
            "{err}"
        );
    }
}
