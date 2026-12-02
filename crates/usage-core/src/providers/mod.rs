//! Provider adapters and the factory that builds them from environment keys.

pub mod opencode_go;
pub mod zai;

use std::sync::Arc;
use std::time::Duration;

use crate::error::Result;
use crate::http::Http;
use crate::keys;
use crate::model::{Provider, Usage};
use crate::provider::Unconfigured;

/// A provider to poll and how often.
pub struct Job {
    pub provider: Box<dyn crate::provider::Provider>,
    pub interval: Duration,
}

/// A key lookup: the key for a provider, or `None` when it is not configured.
pub type KeyLookup = dyn Fn(Provider) -> Option<String>;

/// Builds one [`Job`] per configured provider — a provider is configured when
/// its `*_API_KEY` environment variable is set ([`keys`]). A provider without
/// a key gets an [`Unconfigured`] stand-in that fails every read with the
/// "set <VAR>" hint and never touches the network. Explicit `ids` (the
/// `--provider` flag) replace the "every configured provider" default.
pub fn build_jobs(http: Arc<dyn Http>, ids: Option<&[Provider]>) -> Result<Vec<Job>> {
    build_jobs_with(http, ids, keys::from_env)
}

/// [`build_jobs`] over an explicit key lookup (tests; no environment access).
pub fn build_jobs_with(
    http: Arc<dyn Http>,
    ids: Option<&[Provider]>,
    lookup: impl Fn(Provider) -> Option<String>,
) -> Result<Vec<Job>> {
    let mut selected: Vec<Provider> = match ids {
        Some(ids) if !ids.is_empty() => ids.to_vec(),
        _ => Provider::ALL
            .into_iter()
            .filter(|p| lookup(*p).is_some())
            .collect(),
    };
    let mut seen = Vec::new();
    selected.retain(|p| {
        if seen.contains(p) {
            false
        } else {
            seen.push(*p);
            true
        }
    });
    let mut jobs = Vec::with_capacity(selected.len());
    for provider in selected {
        let interval = provider.default_interval();
        let job = match lookup(provider) {
            None => Job {
                provider: Box::new(Unconfigured::new(provider)),
                interval,
            },
            Some(key) => Job {
                provider: build_provider(
                    provider,
                    key,
                    keys::base_url_from_env(provider).as_deref(),
                    &http,
                ),
                interval,
            },
        };
        jobs.push(job);
    }
    Ok(jobs)
}

/// One adapter with a key. Base URLs come from the environment override
/// (`ZAI_API_BASE`) or the documented default.
pub fn build_provider(
    provider: Provider,
    key: String,
    base_url: Option<&str>,
    http: &Arc<dyn Http>,
) -> Box<dyn crate::provider::Provider> {
    let http: Box<dyn Http> = Box::new(http.clone());
    match provider {
        Provider::OpenCodeGo => Box::new(opencode_go::OpenCodeGo::with_http(
            key,
            base_url.unwrap_or(opencode_go::DEFAULT_BASE_URL),
            http,
        )),
        Provider::Zai => Box::new(zai::Zai::with_http(
            key,
            base_url.unwrap_or(zai::DEFAULT_BASE_URL),
            http,
        )),
    }
}

/// Reads every provider once, in parallel (one thread each), and returns the
/// readings in the given order. This is what `maxtokens-cli --json` runs.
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
    use crate::http::testing::MockHttp;
    use crate::model::WindowStatus;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    fn lookup(keys: &'static [(&str, &str)]) -> impl Fn(Provider) -> Option<String> {
        move |p| {
            keys.iter()
                .find(|(id, _)| *id == p.id())
                .map(|(_, k)| k.to_string())
        }
    }

    #[test]
    fn only_providers_with_keys_become_jobs() {
        let http = Arc::new(MockHttp::default()); // no responses queued: any request would fail
        let jobs = build_jobs_with(http.clone(), None, lookup(&[])).unwrap();
        assert!(jobs.is_empty(), "no keys → no jobs");

        let jobs = build_jobs_with(
            http.clone(),
            None,
            lookup(&[("zai", "k"), ("opencode-go", "k2")]),
        )
        .unwrap();
        let ids: Vec<&str> = jobs.iter().map(|j| j.provider.id()).collect();
        assert_eq!(
            ids,
            ["opencode-go", "zai"],
            "catalog order, only keyed providers"
        );
        assert_eq!(
            jobs[0].interval,
            Duration::from_secs(crate::model::DEFAULT_INTERVAL_SECS)
        );
    }

    #[test]
    fn explicit_ids_win_even_without_a_key_and_dedup() {
        let http = Arc::new(MockHttp::default());
        let jobs = build_jobs_with(
            http,
            Some(&[Provider::Zai, Provider::OpenCodeGo, Provider::Zai]),
            lookup(&[("zai", "k")]),
        )
        .unwrap();
        let ids: Vec<&str> = jobs.iter().map(|j| j.provider.id()).collect();
        assert_eq!(ids, ["zai", "opencode-go"]);
        let readings = fetch_all(&jobs);
        let err = readings[1].error.clone().unwrap();
        assert!(
            err.contains("Set the OPENCODE_GO_API_KEY environment variable"),
            "{err}"
        );
        assert!(readings[1].windows.is_empty());
    }

    #[test]
    fn unconfigured_readings_never_touch_the_transport() {
        let http = Arc::new(MockHttp::default());
        let jobs =
            build_jobs_with(http.clone(), Some(&[Provider::OpenCodeGo]), lookup(&[])).unwrap();
        let readings = fetch_all(&jobs);
        let err = readings[0].error.clone().unwrap();
        assert!(err.contains("OPENCODE_GO_API_KEY"), "{err}");
        assert!(readings[0].fetched_at.is_none());
        assert!(http.seen().is_empty());
    }

    #[test]
    fn real_adapter_end_to_end_over_a_mock_transport() {
        let http = Arc::new(MockHttp::ok(&fixture("opencode_go_usage.json")));
        let jobs =
            build_jobs_with(http.clone(), None, lookup(&[("opencode-go", "sk-test")])).unwrap();
        let readings = fetch_all(&jobs);
        let u = &readings[0];
        assert!(u.error.is_none(), "{:?}", u.error);
        assert_eq!(u.windows.len(), 3);
        assert_eq!(u.windows[1].status, WindowStatus::RateLimited);
        assert!(u.fetched_at.is_some());
        assert_eq!(u.name, "OpenCode Go");
        let seen = http.seen();
        assert_eq!(seen[0].url, "https://opencode.ai/inference/go/v1/usage");
        assert!(seen[0]
            .headers
            .contains(&("Authorization", "Bearer sk-test".to_string())));
    }

    #[test]
    fn zai_base_override_replaces_the_default_host() {
        let http = Arc::new(MockHttp::ok(&fixture("zai_quota_intl.json")));
        let jobs = build_jobs_with(
            http.clone(),
            Some(&[Provider::Zai]),
            lookup(&[("zai", "k")]),
        )
        .unwrap();
        fetch_all(&jobs);
        assert_eq!(
            http.seen()[0].url,
            "https://api.z.ai/api/monitor/usage/quota/limit",
            "no override: the documented host"
        );

        let proxy = Arc::new(MockHttp::ok(&fixture("zai_quota_intl.json")));
        let shared: Arc<dyn Http> = proxy.clone();
        let adapter = build_provider(
            Provider::Zai,
            "k".into(),
            Some("https://proxy.invalid/zai"),
            &shared,
        );
        adapter.usage().unwrap();
        assert_eq!(
            proxy.seen()[0].url,
            "https://proxy.invalid/zai/api/monitor/usage/quota/limit",
            "ZAI_API_BASE replaces the host"
        );
    }
}
