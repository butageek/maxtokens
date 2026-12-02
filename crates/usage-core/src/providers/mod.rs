//! Provider adapters and the factory that builds them from config + keys.

pub mod opencode_go;
pub mod zai;

use std::sync::Arc;
use std::time::Duration;

use crate::config::Config;
use crate::http::Http;
use crate::model::{Provider, Usage};
use crate::provider::Unconfigured;
use crate::secrets::SecretStore;
use crate::Result;

/// A provider to poll and how often.
pub struct Job {
    pub provider: Box<dyn crate::provider::Provider>,
    pub interval: Duration,
}

/// Builds one [`Job`] per configured provider.
///
/// A provider whose key is not stored gets an [`Unconfigured`] stand-in that
/// fails every read with the `maxtokens login <provider>` hint and never
/// touches the network. Explicit `ids` (the `--provider` flag) replace the
/// config's list; config `interval_secs`/`base_url` overrides still apply.
pub fn build_jobs(
    config: &Config,
    store: &dyn SecretStore,
    http: Arc<dyn Http>,
    ids: Option<&[Provider]>,
) -> Result<Vec<Job>> {
    let mut selected: Vec<Provider> = match ids {
        Some(ids) if !ids.is_empty() => ids.to_vec(),
        _ => {
            let ids = config
                .providers
                .iter()
                .map(|p| p.provider())
                .collect::<Result<Vec<_>>>()?;
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            ids
        }
    };
    selected.dedup();
    let mut jobs = Vec::with_capacity(selected.len());
    for provider in selected {
        let interval = config.interval_for(provider);
        let base_url = config.base_url_for(provider).map(str::to_string);
        let job = match store.get(provider.id())? {
            None => Job {
                provider: Box::new(Unconfigured::new(provider)),
                interval,
            },
            Some(key) => Job {
                provider: build_provider(provider, key, base_url, &http),
                interval,
            },
        };
        jobs.push(job);
    }
    Ok(jobs)
}

/// One adapter with a key. Base URLs come from the config override or the
/// documented default.
pub fn build_provider(
    provider: Provider,
    key: String,
    base_url: Option<String>,
    http: &Arc<dyn Http>,
) -> Box<dyn crate::provider::Provider> {
    let http: Box<dyn Http> = Box::new(http.clone());
    match provider {
        Provider::OpenCodeGo => Box::new(opencode_go::OpenCodeGo::with_http(
            key,
            base_url.as_deref().unwrap_or(opencode_go::DEFAULT_BASE_URL),
            http,
        )),
        Provider::Zai => Box::new(zai::Zai::with_http(
            zai::Site::International,
            key,
            base_url.as_deref().unwrap_or(zai::INTERNATIONAL_BASE_URL),
            http,
        )),
        Provider::ZaiCn => Box::new(zai::Zai::with_http(
            zai::Site::China,
            key,
            base_url.as_deref().unwrap_or(zai::CHINA_BASE_URL),
            http,
        )),
    }
}

/// Reads every provider once, in parallel (one thread each), and returns the
/// readings in the given order. This is what `maxtokens --json` runs.
pub fn fetch_all(jobs: &[Job]) -> Vec<Usage> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .iter()
            .map(|job| scope.spawn(|| job.provider.read(job.interval)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a reading thread panicked"))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProviderConfig;
    use crate::http::testing::MockHttp;
    use crate::model::{WindowStatus, DEFAULT_INTERVAL_SECS, MIN_INTERVAL_SECS};
    use crate::secrets::MemoryStore;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn missing_keys_become_unconfigured_jobs_without_network() {
        let config = Config::default();
        let store = MemoryStore::default();
        let jobs = build_jobs(&config, &store, Arc::new(MockHttp::default()), None).unwrap();
        assert!(jobs.is_empty(), "no providers configured → no jobs");

        let config = Config {
            providers: vec![
                ProviderConfig::new("zai"),
                ProviderConfig::new("opencode-go"),
            ],
            ..Config::default()
        };
        let jobs = build_jobs(&config, &store, Arc::new(MockHttp::default()), None).unwrap();
        assert_eq!(jobs.len(), 2);
        let readings = fetch_all(&jobs);
        assert_eq!(readings[0].provider_id(), "zai");
        assert!(readings[0]
            .error
            .as_deref()
            .unwrap()
            .contains("maxtokens login zai"));
        assert_eq!(readings[1].provider_id(), "opencode-go");
        assert!(readings[1].windows.is_empty());
        assert!(readings[1].fetched_at.is_none());
    }

    #[test]
    fn stored_keys_build_adapters_with_config_overrides() {
        let store = MemoryStore::default();
        store.set("zai", "sk-zai").unwrap();
        store.set("zai-cn", "sk-cn").unwrap();
        store.set("opencode-go", "sk-go").unwrap();
        let config = Config {
            providers: vec![
                ProviderConfig::new("zai").with_interval(42),
                ProviderConfig::new("zai-cn").with_base_url("https://cn.example/"),
                ProviderConfig::new("opencode-go").with_interval(7), // below the minimum → raised
            ],
            ..Config::default()
        };
        let jobs = build_jobs(&config, &store, Arc::new(MockHttp::default()), None).unwrap();
        let intervals: Vec<u64> = jobs.iter().map(|j| j.interval.as_secs()).collect();
        assert_eq!(intervals, [42, DEFAULT_INTERVAL_SECS, MIN_INTERVAL_SECS]);
        let ids: Vec<&str> = jobs.iter().map(|j| j.provider.id()).collect();
        assert_eq!(ids, ["zai", "zai-cn", "opencode-go"]);
        assert!(jobs[0].provider.plan().is_none());
    }

    #[test]
    fn explicit_ids_replace_the_config_list() {
        let store = MemoryStore::default();
        store.set("opencode-go", "k").unwrap();
        let config = Config {
            providers: vec![ProviderConfig::new("zai")],
            ..Config::default()
        };
        let jobs = build_jobs(
            &config,
            &store,
            Arc::new(MockHttp::default()),
            Some(&[Provider::OpenCodeGo, Provider::OpenCodeGo]),
        )
        .unwrap();
        assert_eq!(jobs.len(), 1, "duplicates collapse");
        assert_eq!(jobs[0].provider.id(), "opencode-go");
        assert_eq!(jobs[0].interval, Duration::from_secs(DEFAULT_INTERVAL_SECS));
    }

    #[test]
    fn real_adapter_end_to_end_over_a_mock_transport() {
        let store = MemoryStore::default();
        store.set("opencode-go", "k").unwrap();
        let config = Config {
            providers: vec![ProviderConfig::new("opencode-go")],
            ..Config::default()
        };
        let http = Arc::new(MockHttp::ok(&fixture("opencode_go_usage.json")));
        let jobs = build_jobs(&config, &store, http.clone(), None).unwrap();
        let readings = fetch_all(&jobs);
        let u = &readings[0];
        assert!(u.error.is_none(), "{:?}", u.error);
        assert_eq!(u.windows.len(), 3);
        assert_eq!(u.windows[1].status, WindowStatus::RateLimited);
        assert!(u.fetched_at.is_some());
        assert_eq!(u.interval_secs, DEFAULT_INTERVAL_SECS);
        assert_eq!(u.name, "OpenCode Go");
    }

    #[test]
    fn unknown_provider_ids_in_config_are_errors() {
        let err = Config::load_str("[[providers]]\nid = \"cursor\"\n").unwrap_err();
        assert!(
            err.to_string().contains("unknown provider `cursor`"),
            "{err}"
        );
    }
}
