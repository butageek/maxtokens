//! Provider adapters and the factory that builds them from environment keys.

pub mod antigravity;
pub mod codex;
pub mod opencode_go;
pub mod zai;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::error::Result;
use crate::http::Http;
use crate::keys;
use crate::model::{AuthKind, Provider, Usage};
use crate::provider::Unconfigured;

/// Use the Windows system launcher for both login detection and usage.
/// A portable app can be launched from a directory containing other exes.
#[cfg(windows)]
pub fn wsl_command() -> Result<std::process::Command> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| crate::Error::Other("cannot locate Windows System32".into()))?;
    let mut command = std::process::Command::new(root.join("System32/wsl.exe"));
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    Ok(command)
}

/// A provider to poll and how often.
pub struct Job {
    pub provider: Box<dyn crate::provider::Provider>,
    pub interval: Duration,
}

/// A key lookup: the key for a provider, or `None` when it is not configured.
pub type KeyLookup = dyn Fn(Provider) -> Option<String>;

/// Whether a local-CLI provider has a usable login at `home` (for automatic
/// discovery). For Codex this is a parsed `auth.json`; for Antigravity it is
/// the login location's existence (the official `agy usage --json` command
/// decides usability and owns token refresh).
pub fn has_local_login(provider: Provider, home: &Path) -> bool {
    match provider {
        Provider::Codex => codex::has_local_login(home),
        Provider::Antigravity => antigravity::has_local_login(home),
        _ => false,
    }
}

/// Whether a local-CLI provider's credential file/store exists at `home`
/// (even if malformed or expired), so explicit `--provider` selection can
/// surface the exact diagnostic instead of a bare "not configured".
pub fn has_local_auth_file(provider: Provider, home: &Path) -> bool {
    match provider {
        Provider::Codex => codex::has_auth_file(home),
        Provider::Antigravity => antigravity::has_local_login(home),
        _ => false,
    }
}

/// Builds one [`Job`] per configured provider — a provider is configured when
/// its `*_API_KEY` environment variable is set ([`keys`]), or, for a local-CLI
/// provider (Codex, Antigravity), when [`has_local_login`] finds a usable
/// login in its resolved home. A provider without a key gets an
/// [`Unconfigured`] stand-in that fails every read with the "set <VAR>" hint
/// and never touches the network. Explicit `ids` (the `--provider` flag)
/// replace the "every configured provider" default; an explicitly requested
/// local-CLI provider still gets its adapter whenever a credential file/store
/// exists (so a malformed or expired login surfaces its exact diagnostic
/// offline), and an [`Unconfigured`] entry otherwise.
pub fn build_jobs(http: Arc<dyn Http>, ids: Option<&[Provider]>) -> Result<Vec<Job>> {
    let codex_home = codex::resolve_home();
    let antigravity_home = antigravity::resolve_home();
    build_jobs_with_local_homes(http, ids, keys::from_env, move |provider| match provider {
        Provider::Codex => codex_home.clone(),
        Provider::Antigravity => antigravity_home.clone(),
        _ => None,
    })
}

/// [`build_jobs`] over an explicit key lookup (tests; no environment or
/// filesystem access — local-CLI providers need explicit homes via
/// [`build_jobs_with_local_homes`]).
pub fn build_jobs_with(
    http: Arc<dyn Http>,
    ids: Option<&[Provider]>,
    lookup: impl Fn(Provider) -> Option<String>,
) -> Result<Vec<Job>> {
    build_jobs_with_local_homes(http, ids, lookup, |_| None)
}

/// [`build_jobs_with`] plus Codex discovery against an explicit Codex home.
pub fn build_jobs_with_codex_home(
    http: Arc<dyn Http>,
    ids: Option<&[Provider]>,
    lookup: impl Fn(Provider) -> Option<String>,
    codex_home: Option<&Path>,
) -> Result<Vec<Job>> {
    let codex_home = codex_home.map(Path::to_path_buf);
    build_jobs_with_local_homes(http, ids, lookup, move |provider| {
        (provider == Provider::Codex)
            .then(|| codex_home.clone())
            .flatten()
    })
}

/// [`build_jobs_with`] plus per-provider local login homes for every
/// `AuthKind::LocalCli` provider.
pub fn build_jobs_with_local_homes(
    http: Arc<dyn Http>,
    ids: Option<&[Provider]>,
    lookup: impl Fn(Provider) -> Option<String>,
    local_home: impl Fn(Provider) -> Option<PathBuf>,
) -> Result<Vec<Job>> {
    let mut selected: Vec<Provider> = match ids {
        Some(ids) if !ids.is_empty() => ids.to_vec(),
        _ => Provider::ALL
            .into_iter()
            .filter(|provider| {
                lookup(*provider).is_some()
                    || (provider.auth_kind() == AuthKind::LocalCli
                        && local_home(*provider)
                            .is_some_and(|home| has_local_login(*provider, &home)))
            })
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
        let job = if provider.auth_kind() == AuthKind::LocalCli {
            match local_home(provider) {
                Some(home) if has_local_auth_file(provider, &home) => Job {
                    provider: build_provider(
                        provider,
                        home.to_string_lossy().into_owned(),
                        keys::base_url_from_env(provider).as_deref(),
                        &http,
                    ),
                    interval,
                },
                _ => Job {
                    provider: Box::new(Unconfigured::new(provider)),
                    interval,
                },
            }
        } else {
            match lookup(provider) {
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
            }
        };
        jobs.push(job);
    }
    Ok(jobs)
}

/// One adapter with a key. Base URLs come from the environment override
/// (`ZAI_API_BASE` / `CODEX_API_BASE`) or the
/// documented default.
///
/// For local-CLI providers there is no key: `key` is the login root path (the
/// Codex adapter reads auth.json, Antigravity runs agy), and `base_url`
/// is the explicit override (`None` keeps env/config/default resolution
/// inside the adapter).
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
        Provider::Codex => Box::new(codex::Codex::with_http(PathBuf::from(key), base_url, http)),
        Provider::Antigravity => Box::new(antigravity::Antigravity::new(PathBuf::from(key))),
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

    /// A temp Codex home with the given `auth.json` contents (`None` = no
    /// file); the caller removes the directory.
    fn temp_codex_home(auth: Option<&str>) -> std::path::PathBuf {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "maxtokens-mod-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(auth) = auth {
            std::fs::write(dir.join("auth.json"), auth).unwrap();
        }
        dir
    }

    #[test]
    fn codex_is_discovered_from_a_signed_in_home_by_default() {
        let home = temp_codex_home(Some(
            r#"{"tokens":{"access_token":"tok","account_id":"acct"}}"#,
        ));
        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let jobs =
            build_jobs_with_codex_home(http.clone(), None, lookup(&[]), Some(home.as_path()))
                .unwrap();
        assert_eq!(jobs.len(), 1);
        let readings = fetch_all(&jobs);
        assert_eq!(readings[0].provider, Provider::Codex);
        assert_eq!(readings[0].windows.len(), 2, "{:?}", readings[0].error);
        assert_eq!(
            http.seen()[0].url,
            "https://chatgpt.com/backend-api/wham/usage"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn explicit_codex_with_an_api_key_login_errors_offline() {
        let home = temp_codex_home(Some(r#"{"OPENAI_API_KEY":"sk-synthetic"}"#));
        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let jobs = build_jobs_with_codex_home(
            http.clone(),
            Some(&[Provider::Codex]),
            lookup(&[]),
            Some(home.as_path()),
        )
        .unwrap();
        let readings = fetch_all(&jobs);
        let err = readings[0].error.clone().unwrap();
        assert!(err.contains("has no ChatGPT subscription quota"), "{err}");
        assert!(http.seen().is_empty(), "the diagnostic needs no network");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn explicit_codex_without_auth_file_is_unconfigured() {
        let home = temp_codex_home(None);
        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let jobs = build_jobs_with_codex_home(
            http.clone(),
            Some(&[Provider::Codex]),
            lookup(&[]),
            Some(home.as_path()),
        )
        .unwrap();
        let readings = fetch_all(&jobs);
        let err = readings[0].error.clone().unwrap();
        assert!(err.contains("codex login"), "{err}");
        assert!(http.seen().is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn antigravity_is_discovered_from_a_signed_in_home_by_default() {
        let home =
            std::env::temp_dir().join(format!("maxtokens-mod-antigravity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let cli = home.join("antigravity-cli");
        std::fs::create_dir_all(&cli).unwrap();
        std::fs::write(cli.join("antigravity-oauth-token"), "").unwrap();
        let http = Arc::new(MockHttp::default());
        let home_for_lookup = home.clone();
        let jobs = build_jobs_with_local_homes(http, None, lookup(&[]), move |provider| {
            (provider == Provider::Antigravity).then(|| home_for_lookup.clone())
        })
        .unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].provider.id(), "antigravity");
        // Quota retrieval (official `agy usage --json`) is covered with an
        // injected CLI runner in the provider's own unit tests.
        let _ = std::fs::remove_dir_all(&home);
    }
}
