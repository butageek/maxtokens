//! Everything below the desktop shell: keys (environment first, then the OS
//! credential store — `usage_core::keystore`) → jobs → [`Scheduler`], plus
//! the strings the tray shows. No Tauri or GPUI types here, so it is
//! unit-tested on every host that can build the workspace.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use usage_core::http::{Http, UreqHttp};
use usage_core::keystore::{self, KeyStore};
use usage_core::model::{AuthKind, Provider, Usage};
use usage_core::providers::{antigravity, build_jobs_with_local_homes, build_provider, codex, Job};
use usage_core::scheduler::Scheduler;
use usage_core::{keys, Error, Result};

use crate::update::{self, State};

/// How often the shell looks for new readings to push to the window/tray.
pub const UI_TICK: Duration = Duration::from_secs(1);

pub struct Host {
    keys: Arc<dyn KeyStore>,
    /// The shared HTTP agent; `None` when it could not be built (then
    /// `startup_error` says why and nothing is polled).
    http: Option<Arc<dyn Http>>,
    /// Replaced wholesale by [`Host::reconfigure`] when a key changes: the
    /// adapters hold their key, so a new key means new jobs. The old
    /// scheduler's threads stop on its drop.
    scheduler: Mutex<Scheduler>,
    /// Why providers could not be polled at all (the HTTP agent failed to
    /// build). Shown in the tray/window instead of crashing at startup.
    pub startup_error: Option<String>,
    /// Per-provider local-CLI login roots (Codex `~/.codex`, Antigravity
    /// `~/.gemini`), resolved at startup or replaced by a manual
    /// login-location preference. Empty in tests built over [`Host::with_http`],
    /// so they never touch the development machine's real logins.
    login_homes: Mutex<HashMap<Provider, PathBuf>>,
}

fn default_login_homes() -> HashMap<Provider, PathBuf> {
    let mut homes = HashMap::new();
    if let Some(home) = codex::resolve_home() {
        homes.insert(Provider::Codex, home);
    }
    if let Some(home) = antigravity::resolve_home() {
        homes.insert(Provider::Antigravity, home);
    }
    homes
}

impl Host {
    /// Starts polling; never fails — a startup problem becomes
    /// `startup_error` and an empty scheduler.
    pub fn start(keys: Arc<dyn KeyStore>) -> Host {
        Host::start_with_login_homes(keys, default_login_homes())
    }

    /// [`Host::start`] with explicit local-CLI login roots (the app's
    /// resolved prefs overrides or defaults).
    pub fn start_with_login_homes(
        keys: Arc<dyn KeyStore>,
        login_homes: HashMap<Provider, PathBuf>,
    ) -> Host {
        match Host::try_start_with_login_homes(keys, login_homes) {
            Ok(host) => host,
            Err(e) => Host {
                keys: Arc::new(keystore::MemoryStore::new()),
                http: None,
                scheduler: Mutex::new(Scheduler::start(Vec::new()).expect("no jobs")),
                startup_error: Some(e.to_string()),
                login_homes: Mutex::new(HashMap::new()),
            },
        }
    }

    pub fn try_start(keys: Arc<dyn KeyStore>) -> Result<Host> {
        Host::try_start_with_login_homes(keys, default_login_homes())
    }

    pub fn try_start_with_login_homes(
        keys: Arc<dyn KeyStore>,
        login_homes: HashMap<Provider, PathBuf>,
    ) -> Result<Host> {
        Host::with_http_and_login_homes(UreqHttp::shared()?, keys, login_homes)
    }

    /// Over an injected transport (tests): the real agent, or a fake. No
    /// local logins are configured, so unit tests never touch the development
    /// machine's real `~/.codex` or `~/.gemini`.
    pub fn with_http(http: Arc<dyn Http>, keys: Arc<dyn KeyStore>) -> Result<Host> {
        Host::with_http_and_login_homes(http, keys, HashMap::new())
    }

    /// [`Host::with_http`] with an explicit Codex home (tests point this at
    /// a temp directory holding a synthetic `auth.json`).
    pub fn with_http_and_codex_home(
        http: Arc<dyn Http>,
        keys: Arc<dyn KeyStore>,
        codex_home: Option<PathBuf>,
    ) -> Result<Host> {
        let mut homes = HashMap::new();
        if let Some(home) = codex_home {
            homes.insert(Provider::Codex, home);
        }
        Host::with_http_and_login_homes(http, keys, homes)
    }

    /// [`Host::with_http`] with explicit local-CLI login roots.
    pub fn with_http_and_login_homes(
        http: Arc<dyn Http>,
        keys: Arc<dyn KeyStore>,
        login_homes: HashMap<Provider, PathBuf>,
    ) -> Result<Host> {
        let scheduler = Scheduler::start(jobs(http.clone(), keys.as_ref(), &login_homes)?)?;
        Ok(Host {
            keys,
            http: Some(http),
            scheduler: Mutex::new(scheduler),
            startup_error: None,
            login_homes: Mutex::new(login_homes),
        })
    }

    /// The login root this host discovers `provider`'s local login in, if any.
    pub fn login_home(&self, provider: Provider) -> Option<PathBuf> {
        self.login_homes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&provider)
            .cloned()
    }

    /// The Codex home this host discovers the CLI login in, if any.
    pub fn codex_home(&self) -> Option<PathBuf> {
        self.login_home(Provider::Codex)
    }

    pub fn keys(&self) -> &dyn KeyStore {
        self.keys.as_ref()
    }

    /// Rebuilds the polling jobs from the current keys (after a key was saved
    /// or removed in the settings view). On failure the old scheduler stays.
    pub fn reconfigure(&self) -> Result<()> {
        let http = self
            .http
            .clone()
            .ok_or_else(|| Error::Other("the HTTP agent is unavailable".into()))?;
        let homes = self
            .login_homes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let scheduler = Scheduler::start(jobs(http, self.keys.as_ref(), &homes)?)?;
        *self.scheduler.lock().unwrap_or_else(|e| e.into_inner()) = scheduler;
        Ok(())
    }

    /// Replaces one local-CLI provider's login root and rebuilds the polling
    /// jobs. On failure the old homes and scheduler stay.
    pub fn set_login_home(&self, provider: Provider, home: Option<PathBuf>) -> Result<()> {
        let http = self
            .http
            .clone()
            .ok_or_else(|| Error::Other("the HTTP agent is unavailable".into()))?;
        let mut homes = self
            .login_homes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match home {
            Some(home) => {
                homes.insert(provider, home);
            }
            None => {
                homes.remove(&provider);
            }
        }
        let scheduler = Scheduler::start(jobs(http, self.keys.as_ref(), &homes)?)?;
        *self.login_homes.lock().unwrap_or_else(|e| e.into_inner()) = homes;
        *self.scheduler.lock().unwrap_or_else(|e| e.into_inner()) = scheduler;
        Ok(())
    }

    /// Replaces the Codex home used for local-login discovery and rebuilds
    /// the polling jobs.
    pub fn set_codex_home(&self, codex_home: Option<PathBuf>) -> Result<()> {
        self.set_login_home(Provider::Codex, codex_home)
    }

    pub fn readings(&self) -> Vec<Usage> {
        self.scheduler
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .readings()
    }

    pub fn refresh(&self) {
        self.scheduler
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .refresh();
    }

    /// Blocks until every provider has answered once (success or error) or
    /// `timeout` passes. Returns whether all had.
    pub fn wait_first_round(&self, timeout: Duration) -> bool {
        self.scheduler
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .wait_first_round(timeout)
    }

    /// Rebuilds the jobs and waits for `provider`'s first reading (the
    /// settings view's Recheck action for local-CLI providers). Falls back to
    /// a one-shot read when no job was created, so a missing/malformed login
    /// still surfaces the adapter's diagnostic.
    pub fn recheck_provider(&self, provider: Provider, timeout: Duration) -> Result<Usage> {
        self.reconfigure()?;
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(reading) = self.readings().into_iter().find(|u| u.provider == provider) {
                if reading.fetched_at.is_some() || reading.error.is_some() {
                    return Ok(reading);
                }
            } else {
                return self.test_key(provider, "");
            }
            if std::time::Instant::now() >= deadline {
                return Err(Error::Other(format!(
                    "{}: timed out checking the login",
                    provider.id()
                )));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// One reading with `raw_key` — the settings view's "Test" button —
    /// without saving anything. A blank `raw_key` tests the key the app is
    /// already using (environment, then the store). Never fails on a rejected
    /// key: that is the reading's `error`.
    pub fn test_key(&self, provider: Provider, raw_key: &str) -> Result<Usage> {
        let http = self
            .http
            .clone()
            .ok_or_else(|| Error::Other("the HTTP agent is unavailable".into()))?;
        // Local-CLI providers have no key to paste: test the local login
        // instead, re-reading its credential exactly as the poller does.
        if provider.auth_kind() == AuthKind::LocalCli {
            let home = self
                .login_home(provider)
                .ok_or_else(|| Error::no_key(provider))?;
            let base_url = keys::base_url_from_env(provider);
            let adapter = build_provider(
                provider,
                home.to_string_lossy().into_owned(),
                base_url.as_deref(),
                &http,
            );
            return Ok(adapter.read(provider.default_interval()));
        }
        let key = match keystore::validate(raw_key) {
            Ok(key) => key,
            Err(_) if raw_key.trim().is_empty() => keystore::resolve(provider, self.keys.as_ref())?
                .filter(|k| k.source == keystore::KeySource::Store)
                .map(|k| k.key)
                .ok_or_else(|| {
                    Error::Other(format!(
                        "{}: no saved key to test — paste one first",
                        provider.id()
                    ))
                })?,
            Err(e) => return Err(e),
        };
        let base_url = keys::base_url_from_env(provider);
        let adapter = build_provider(provider, key, base_url.as_deref(), &http);
        Ok(adapter.read(provider.default_interval()))
    }
}

/// One job per provider that has a key (environment first, then the store),
/// plus local-CLI providers whose configured login home holds a usable login.
/// A store that cannot be read is reported on stderr and treated as empty:
/// the settings view shows the reason too.
fn jobs(
    http: Arc<dyn Http>,
    keys: &dyn KeyStore,
    login_homes: &HashMap<Provider, PathBuf>,
) -> Result<Vec<Job>> {
    build_jobs_with_local_homes(
        http,
        None,
        |p| {
            if p.auth_kind() == AuthKind::LocalCli {
                return None;
            }
            match keystore::resolve(p, keys) {
                Ok(Some(resolved)) => Some(resolved.key),
                Ok(None) => None,
                Err(e) => {
                    eprintln!("maxtokens: {e}");
                    None
                }
            }
        },
        |p| login_homes.get(&p).cloned(),
    )
}

/// One tray menu entry: id (empty for informational lines), text, enabled.
#[derive(Debug)]
pub struct MenuLine {
    pub id: &'static str,
    pub text: String,
    pub enabled: bool,
}

/// Tooltip: the tightest window of each provider, one line, bounded so
/// Windows does not cut it mid-way.
pub fn tooltip(readings: &[Usage], startup_error: Option<&str>) -> String {
    if let Some(e) = startup_error {
        return truncate(format!("MaxTokens — {e}"));
    }
    if readings.is_empty() {
        return "MaxTokens — no providers configured yet (open it to add an API key)".to_string();
    }
    let parts: Vec<String> = readings.iter().map(provider_headline).collect();
    truncate(format!("MaxTokens — {}", parts.join(" · ")))
}

fn provider_headline(u: &Usage) -> String {
    if u.windows.is_empty() {
        let reason = match &u.error {
            Some(e) if e.contains("no Codex CLI login") || e.contains("no Antigravity") => {
                "not signed in".to_string()
            }
            Some(e) if e.contains("no API key set") => "no key".to_string(),
            Some(_) => "error".to_string(),
            None => "waiting…".to_string(),
        };
        return format!("{} {reason}", short_name(u));
    }
    match u.tightest_window() {
        Some(w) if w.is_limited() => format!("{} {} limited", short_name(u), w.label),
        Some(w) => format!(
            "{} {}% left",
            short_name(u),
            w.remaining_percent.round() as i64
        ),
        None => format!("{} no data", short_name(u)),
    }
}

/// Shorter names for the tray: "z.ai GLM Coding Plan" → "z.ai".
fn short_name(u: &Usage) -> &str {
    match u.provider_id() {
        "zai" => "z.ai",
        "codex" => "Codex",
        "antigravity" => "Antigravity",
        other => other,
    }
}

/// The tray menu, kept minimal: **Open** and **Settings** (the settings
/// window), then updates — "Check for updates", "Install update vX" when
/// one is pending, a status line only while something is in flight or went
/// wrong, "Releases page" — then **Quit**. Usage stays in the flyout and
/// the tooltip.
pub fn menu_lines(update: &State) -> Vec<MenuLine> {
    let mut lines = vec![
        MenuLine {
            id: "open",
            text: "Open".into(),
            enabled: true,
        },
        MenuLine {
            id: "settings",
            text: "Settings".into(),
            enabled: true,
        },
    ];
    lines.push(MenuLine {
        id: "",
        text: "─".into(),
        enabled: false,
    });
    lines.extend(update_lines(update));
    lines.push(MenuLine {
        id: "",
        text: "─".into(),
        enabled: false,
    });
    lines.push(MenuLine {
        id: "quit",
        text: "Quit".into(),
        enabled: true,
    });
    lines
}

/// "Check for updates" (always), "Install update vX" (when one is pending),
/// the status line while checking, installing or after a failure — "up to
/// date" and "vX available" need no line of their own — "Releases page".
fn update_lines(update: &State) -> Vec<MenuLine> {
    let busy = matches!(update, State::Checking | State::Installing(_));
    let mut lines = vec![MenuLine {
        id: "check-updates",
        text: "Check for updates…".into(),
        enabled: !busy,
    }];
    if let Some((text, enabled)) = update::install_item(update) {
        lines.push(MenuLine {
            id: "install-update",
            text,
            enabled,
        });
    }
    let say_status = matches!(
        update,
        State::Checking | State::Failed(_) | State::Installing(_) | State::InstallFailed(_)
    );
    if let Some(status) = update::status_line(update).filter(|_| say_status) {
        lines.push(MenuLine {
            id: "",
            text: truncate(format!("   {status}")),
            enabled: false,
        });
    }
    lines.push(MenuLine {
        id: "releases-page",
        text: "Releases page".into(),
        enabled: true,
    });
    lines
}

/// Windows truncates tooltips at 127 characters; cut earlier on a boundary.
fn truncate(s: String) -> String {
    const MAX: usize = 120;
    if s.chars().count() <= MAX {
        return s;
    }
    let cut: String = s.chars().take(MAX - 1).collect();
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use usage_core::keystore::MemoryStore;
    use usage_core::model::{QuotaWindow, Scope};

    fn reading(provider: Provider, used: &[(&str, &str, f64)]) -> Usage {
        let mut u = Usage::empty(provider, Duration::from_secs(60));
        u.fetched_at = Some(Utc::now());
        u.windows = used
            .iter()
            .map(|(id, label, pct)| QuotaWindow::new(id, label, *pct, Scope::Shared))
            .collect();
        u
    }

    #[test]
    fn tooltip_is_short_and_names_each_provider() {
        let readings = vec![
            reading(
                Provider::Zai,
                &[("five-hour", "5-hour", 22.0), ("weekly", "Weekly", 80.0)],
            ),
            reading(Provider::OpenCodeGo, &[("weekly", "Weekly", 100.0)]),
        ];
        let tip = tooltip(&readings, None);
        assert_eq!(
            tip,
            "MaxTokens — z.ai 20% left · opencode-go Weekly limited"
        );
        assert_eq!(
            tooltip(&[], None),
            "MaxTokens — no providers configured yet (open it to add an API key)"
        );
        assert!(tooltip(&readings, Some("agent: bad")).starts_with("MaxTokens — agent: bad"));
    }

    #[test]
    fn menu_is_open_settings_updates_quit() {
        let lines = menu_lines(&State::Unknown);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Open",
                "Settings",
                "─",
                "Check for updates…",
                "Releases page",
                "─",
                "Quit"
            ]
        );
        assert_eq!(lines[0].id, "open");
        assert_eq!(lines[1].id, "settings");
        assert!(lines[1].enabled);
        assert_eq!(lines[3].id, "check-updates");
        assert_eq!(lines[4].id, "releases-page");
        assert_eq!(lines.last().unwrap().id, "quit");
        assert!(lines.last().unwrap().enabled);
        // No usage in the menu: the flyout and the tooltip carry it.
        assert!(lines.iter().all(|l| !l.text.contains('%')));
    }

    #[test]
    fn menu_update_group_follows_the_updater_state() {
        let group = |state: &State| {
            menu_lines(state)
                .iter()
                .skip_while(|l| l.id != "check-updates")
                .take_while(|l| !l.id.is_empty() || l.text != "─")
                .map(|l| (l.id, l.text.clone(), l.enabled))
                .collect::<Vec<_>>()
        };
        let unknown = group(&State::Unknown);
        assert_eq!(
            unknown,
            vec![
                ("check-updates", "Check for updates…".into(), true),
                ("releases-page", "Releases page".into(), true),
            ]
        );
        // An available update adds the install item — and no status line: the
        // item says it.
        let available = group(&State::Available("0.1.1".into()));
        assert_eq!(
            available,
            vec![
                ("check-updates", "Check for updates…".into(), true),
                ("install-update", "Install update v0.1.1".into(), true),
                ("releases-page", "Releases page".into(), true),
            ]
        );
        let checking = group(&State::Checking);
        assert!(!checking[0].2, "no re-check while checking");
        assert_eq!(checking[1].1, "   Checking for updates…");
        let installing = group(&State::Installing("0.1.1".into()));
        assert!(
            !installing[0].2 && !installing[1].2,
            "nothing to click while installing"
        );
        assert_eq!(installing[1].1, "Installing v0.1.1…");
        let failed_check = group(&State::Failed("offline".into()));
        assert!(
            failed_check[1].1.contains("offline"),
            "{}",
            failed_check[1].1
        );
        assert!(failed_check[0].2, "and a fresh check is possible");
        let failed = group(&State::InstallFailed("0.1.1".into()));
        assert_eq!(failed[1].1, "Install update v0.1.1");
        assert!(failed[1].2, "the item stays and can be retried");
        assert!(failed[2].1.contains("update.log"), "{}", failed[2].1);
        assert!(failed[0].2, "and a fresh check is possible");
    }

    #[test]
    fn truncate_keeps_a_tail_marker() {
        let long = "x".repeat(200);
        let t = truncate(long);
        assert_eq!(t.chars().count(), 120);
        assert!(t.ends_with('…'));
        assert_eq!(truncate("short".into()), "short");
    }

    /// Answers the z.ai fixture for `Bearer good`, 401 for any other key —
    /// no socket, no real key.
    struct FakeHttp {
        body: String,
        seen: Mutex<Vec<String>>,
    }

    impl Http for FakeHttp {
        fn send(
            &self,
            request: &usage_core::http::Request,
        ) -> usage_core::Result<usage_core::http::Response> {
            let key = request
                .headers
                .iter()
                .find(|(name, _)| *name == "Authorization")
                .map(|(_, value)| value.clone())
                .unwrap_or_default();
            self.seen.lock().unwrap().push(key.clone());
            if key == "Bearer good" {
                Ok(usage_core::http::Response::ok(self.body.clone()))
            } else {
                Ok(usage_core::http::Response {
                    status: 401,
                    body: String::new(),
                })
            }
        }
    }

    /// The `Authorization` headers the fake transport saw, in order.
    fn seen(http: &FakeHttp) -> Vec<String> {
        http.seen.lock().unwrap().clone()
    }

    fn fake_http() -> Arc<FakeHttp> {
        // `crates/maxtokens-logic/..` is `crates/`; the fixtures live beside
        // this crate in `usage-core`, in every layout the workspace uses.
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../usage-core/fixtures/zai_quota_intl.json"
        );
        Arc::new(FakeHttp {
            body: std::fs::read_to_string(fixture).expect("the synthetic z.ai fixture"),
            seen: Mutex::new(Vec::new()),
        })
    }

    #[test]
    fn a_host_without_keys_polls_nothing_and_reconfigures_when_one_is_saved() {
        let http = fake_http();
        let keys = Arc::new(MemoryStore::new());
        let host = Host::with_http(http.clone(), keys.clone()).unwrap();
        assert!(host.startup_error.is_none());
        assert!(host.readings().is_empty());
        assert!(http.seen.lock().unwrap().is_empty(), "no key, no request");

        keys.set(Provider::Zai, "good").unwrap();
        host.reconfigure().unwrap();
        assert!(
            host.scheduler
                .lock()
                .unwrap()
                .wait_first_round(Duration::from_secs(5)),
            "the new provider is polled right away"
        );
        let readings = host.readings();
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].provider_id(), "zai");
        assert_eq!(readings[0].windows.len(), 3, "{readings:?}");
        assert!(readings[0].error.is_none(), "{readings:?}");
        assert_eq!(seen(&http), ["Bearer good"]);

        // A replaced key is what the next poll sends.
        keys.set(Provider::Zai, "bad").unwrap();
        host.reconfigure().unwrap();
        assert!(host
            .scheduler
            .lock()
            .unwrap()
            .wait_first_round(Duration::from_secs(5)));
        let readings = host.readings();
        assert!(readings[0].windows.is_empty(), "{readings:?}");
        assert!(
            readings[0].error.as_deref().unwrap().contains("rejected"),
            "{readings:?}"
        );
        assert_eq!(seen(&http), ["Bearer good", "Bearer bad"]);

        keys.delete(Provider::Zai).unwrap();
        host.reconfigure().unwrap();
        assert!(host.readings().is_empty(), "no key again: no job");
    }

    #[test]
    fn test_key_fetches_once_without_saving() {
        let http = fake_http();
        let keys = Arc::new(MemoryStore::with(&[(Provider::Zai, "saved-key")]));
        let host = Host::with_http(http.clone(), keys.clone()).unwrap();
        // The scheduler polls the saved key once at startup; let that land
        // so the requests counted below are the tests' own.
        assert!(host.wait_first_round(Duration::from_secs(5)));
        assert_eq!(seen(&http), ["Bearer saved-key"]);

        let usage = host.test_key(Provider::Zai, " good ").unwrap();
        assert_eq!(usage.windows.len(), 3, "{usage:?}");
        assert!(usage.error.is_none(), "{usage:?}");
        assert_eq!(
            keys.get(Provider::Zai).unwrap().as_deref(),
            Some("saved-key"),
            "nothing saved"
        );

        // The saved key (rejected by the fake API) → an error in the reading, not a failure.
        let usage = host.test_key(Provider::Zai, "   ").unwrap();
        assert!(usage.windows.is_empty());
        assert!(
            usage.error.as_deref().unwrap().contains("rejected"),
            "{usage:?}"
        );

        // What cannot be a key is refused before any request.
        let err = host.test_key(Provider::Zai, "has space").unwrap_err();
        assert!(err.to_string().contains("whitespace"), "{err}");
        let err = host.test_key(Provider::OpenCodeGo, "").unwrap_err();
        assert!(err.to_string().contains("no saved key"), "{err}");
        assert_eq!(
            seen(&http),
            ["Bearer saved-key", "Bearer good", "Bearer saved-key"],
            "one request per plausible key, nothing saved or sent for the rest"
        );
    }

    /// A temp Codex home holding a synthetic `auth.json`, removed on drop.
    struct TempCodexHome(std::path::PathBuf);

    impl TempCodexHome {
        fn with_auth(auth: &str) -> TempCodexHome {
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "maxtokens-host-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("auth.json"), auth).unwrap();
            TempCodexHome(dir)
        }
    }

    impl Drop for TempCodexHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn codex_fake_http() -> Arc<FakeHttp> {
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../usage-core/fixtures/codex_usage.json"
        );
        Arc::new(FakeHttp {
            body: std::fs::read_to_string(fixture).expect("the synthetic Codex fixture"),
            seen: Mutex::new(Vec::new()),
        })
    }

    #[test]
    fn a_codex_login_in_an_explicit_home_is_polled_and_testable() {
        let home = TempCodexHome::with_auth(
            r#"{"tokens":{"access_token":"good","account_id":"acct-synthetic"}}"#,
        );
        let http = codex_fake_http();
        let host = Host::with_http_and_codex_home(
            http.clone(),
            Arc::new(MemoryStore::new()),
            Some(home.0.clone()),
        )
        .unwrap();
        assert_eq!(host.codex_home(), Some(home.0.clone()));
        assert!(
            host.wait_first_round(Duration::from_secs(5)),
            "Codex is polled right away"
        );
        let readings = host.readings();
        assert_eq!(readings.len(), 1, "{readings:?}");
        assert_eq!(readings[0].provider_id(), "codex");
        assert_eq!(readings[0].windows.len(), 2, "{readings:?}");
        assert!(readings[0].error.is_none(), "{:?}", readings[0].error);
        assert_eq!(readings[0].plan.as_deref(), Some("Plus"));
        assert_eq!(seen(&http), ["Bearer good"]);

        // Test needs no pasted key: it re-reads the local login.
        let usage = host.test_key(Provider::Codex, "").unwrap();
        assert_eq!(usage.windows.len(), 2, "{usage:?}");
        assert!(usage.error.is_none(), "{usage:?}");
        assert_eq!(seen(&http), ["Bearer good", "Bearer good"]);
    }

    #[test]
    fn setting_a_codex_home_rebuilds_the_jobs() {
        // Start without Codex (no home), then point at a synthetic login:
        // Codex appears in the readings without restarting the host.
        let http = codex_fake_http();
        let host = Host::with_http(http.clone(), Arc::new(MemoryStore::new())).unwrap();
        assert!(host.readings().is_empty());
        let home = TempCodexHome::with_auth(
            r#"{"tokens":{"access_token":"good","account_id":"acct-synthetic"}}"#,
        );
        host.set_codex_home(Some(home.0.clone())).unwrap();
        assert_eq!(host.codex_home(), Some(home.0.clone()));
        assert!(
            host.wait_first_round(Duration::from_secs(5)),
            "Codex is polled after the home is set"
        );
        let readings = host.readings();
        assert_eq!(readings.len(), 1, "{readings:?}");
        assert_eq!(readings[0].provider_id(), "codex");
        assert!(readings[0].error.is_none(), "{:?}", readings[0].error);
        // Clearing the home removes Codex again.
        host.set_codex_home(None).unwrap();
        assert!(host.readings().is_empty(), "{:?}", host.readings());
    }

    #[test]
    fn recheck_provider_rebuilds_and_returns_the_first_reading() {
        let home = TempCodexHome::with_auth(
            r#"{"tokens":{"access_token":"good","account_id":"acct-synthetic"}}"#,
        );
        let host = Host::with_http_and_codex_home(
            codex_fake_http(),
            Arc::new(MemoryStore::new()),
            Some(home.0.clone()),
        )
        .unwrap();
        let usage = host
            .recheck_provider(Provider::Codex, Duration::from_secs(5))
            .unwrap();
        assert_eq!(usage.windows.len(), 2, "{usage:?}");
        assert!(usage.error.is_none(), "{usage:?}");

        let host = Host::with_http(fake_http(), Arc::new(MemoryStore::new())).unwrap();
        let err = host
            .recheck_provider(Provider::Codex, Duration::from_secs(1))
            .unwrap_err();
        assert!(err.to_string().contains("codex login"), "{err}");
    }

    #[test]
    fn a_host_without_a_codex_home_never_discovers_one() {
        // `with_http` configures no Codex home, so even on a machine with a
        // real `~/.codex/auth.json` these tests stay hermetic.
        let http = fake_http();
        let host = Host::with_http(http.clone(), Arc::new(MemoryStore::new())).unwrap();
        assert!(host.codex_home().is_none());
        assert!(host.readings().is_empty(), "no key, no Codex home, no job");
        let err = host.test_key(Provider::Codex, "").unwrap_err();
        assert!(err.to_string().contains("codex login"), "{err}");
        assert!(http.seen.lock().unwrap().is_empty(), "nothing was sent");
    }

    #[test]
    fn provider_headline_names_a_missing_codex_login() {
        let mut u = Usage::empty(Provider::Codex, Duration::from_secs(60));
        u.error = Some("codex: no Codex CLI login found. Run `codex login` …".into());
        assert_eq!(provider_headline(&u), "Codex not signed in");
    }

    #[test]
    fn provider_headline_names_a_missing_antigravity_login() {
        let mut u = Usage::empty(Provider::Antigravity, Duration::from_secs(60));
        u.error = Some("antigravity: no Antigravity CLI login found. Run `agy` …".into());
        assert_eq!(provider_headline(&u), "Antigravity not signed in");
    }
}
