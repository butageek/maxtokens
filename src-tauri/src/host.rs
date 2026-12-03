//! Everything below the shell: keys (environment first, then the OS
//! credential store — `usage_core::keystore`) → jobs → [`Scheduler`], plus
//! the strings the tray shows. No Tauri types here, so it is unit-tested on
//! every host that can build the crate.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use usage_core::http::{Http, UreqHttp};
use usage_core::keystore::{self, KeyStore};
use usage_core::model::{Provider, Usage};
use usage_core::providers::{build_jobs_with, build_provider, Job};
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
}

impl Host {
    /// Starts polling; never fails — a startup problem becomes
    /// `startup_error` and an empty scheduler.
    pub fn start(keys: Arc<dyn KeyStore>) -> Host {
        match Host::try_start(keys) {
            Ok(host) => host,
            Err(e) => Host {
                keys: Arc::new(keystore::MemoryStore::new()),
                http: None,
                scheduler: Mutex::new(Scheduler::start(Vec::new()).expect("no jobs")),
                startup_error: Some(e.to_string()),
            },
        }
    }

    pub fn try_start(keys: Arc<dyn KeyStore>) -> Result<Host> {
        Host::with_http(UreqHttp::shared()?, keys)
    }

    /// Over an injected transport (tests): the real agent, or a fake.
    pub fn with_http(http: Arc<dyn Http>, keys: Arc<dyn KeyStore>) -> Result<Host> {
        let scheduler = Scheduler::start(jobs(http.clone(), keys.as_ref())?)?;
        Ok(Host {
            keys,
            http: Some(http),
            scheduler: Mutex::new(scheduler),
            startup_error: None,
        })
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
        let scheduler = Scheduler::start(jobs(http, self.keys.as_ref())?)?;
        *self.scheduler.lock().unwrap_or_else(|e| e.into_inner()) = scheduler;
        Ok(())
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

    /// One reading with `raw_key` — the settings view's "Test" button —
    /// without saving anything. A blank `raw_key` tests the key the app is
    /// already using (environment, then the store). Never fails on a rejected
    /// key: that is the reading's `error`.
    pub fn test_key(&self, provider: Provider, raw_key: &str) -> Result<Usage> {
        let http = self
            .http
            .clone()
            .ok_or_else(|| Error::Other("the HTTP agent is unavailable".into()))?;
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

/// One job per provider that has a key (environment first, then the store).
/// A store that cannot be read is reported on stderr and treated as empty:
/// the settings view shows the reason too.
fn jobs(http: Arc<dyn Http>, keys: &dyn KeyStore) -> Result<Vec<Job>> {
    build_jobs_with(http, None, |p| match keystore::resolve(p, keys) {
        Ok(Some(resolved)) => Some(resolved.key),
        Ok(None) => None,
        Err(e) => {
            eprintln!("maxtokens: {e}");
            None
        }
    })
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
        other => other,
    }
}

/// Menu: actions, then updates (check / install / releases page + status),
/// then one summary line per provider (plus its error), then quit.
pub fn menu_lines(
    readings: &[Usage],
    startup_error: Option<&str>,
    update: &State,
) -> Vec<MenuLine> {
    let mut lines = vec![
        MenuLine {
            id: "toggle",
            text: "Open MaxTokens".into(),
            enabled: true,
        },
        MenuLine {
            id: "refresh",
            text: "Refresh now".into(),
            enabled: true,
        },
        MenuLine {
            id: "",
            text: "─".into(),
            enabled: false,
        },
    ];
    lines.extend(update_lines(update));
    lines.push(MenuLine {
        id: "",
        text: "─".into(),
        enabled: false,
    });
    if let Some(e) = startup_error {
        lines.push(MenuLine {
            id: "",
            text: truncate(format!("⚠ {e}")),
            enabled: false,
        });
    }
    if readings.is_empty() && startup_error.is_none() {
        let vars = Provider::ALL
            .iter()
            .map(|p| keys::key_var(*p))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(MenuLine {
            id: "",
            text: truncate(format!(
                "No providers configured — add an API key in the window, or set {vars}"
            )),
            enabled: false,
        });
    }
    for u in readings {
        let title = match (&u.plan, u.fetched_at) {
            (Some(plan), Some(_)) => format!("{} ({plan})", u.name),
            (None, Some(_)) => u.name.clone(),
            (_, None) => format!(
                "{} — {}",
                u.name,
                if u.error.is_some() {
                    "no reading"
                } else {
                    "waiting…"
                }
            ),
        };
        lines.push(MenuLine {
            id: "",
            text: title,
            enabled: false,
        });
        if !u.windows.is_empty() {
            lines.push(MenuLine {
                id: "",
                text: format!("   {}", usage_core::summarize(u)),
                enabled: false,
            });
        }
        if let Some(e) = &u.error {
            lines.push(MenuLine {
                id: "",
                text: truncate(format!("   ⚠ {e}")),
                enabled: false,
            });
        }
    }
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
/// a disabled status line when there is something to say, "Releases page".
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
    if let Some(status) = update::status_line(update) {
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
    fn menu_lists_actions_then_providers() {
        let mut readings = vec![reading(Provider::Zai, &[("five-hour", "5-hour", 22.0)])];
        readings[0].plan = Some("Pro".into());
        let mut go = reading(Provider::OpenCodeGo, &[]);
        go.fetched_at = None;
        go.error = Some(
            "opencode-go: no API key set. Set the OPENCODE_GO_API_KEY environment variable".into(),
        );
        readings.push(go);
        let lines = menu_lines(&readings, None, &State::Unknown);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts[0], "Open MaxTokens");
        assert_eq!(lines[0].id, "toggle");
        assert_eq!(texts[1], "Refresh now");
        assert_eq!(texts[2], "─");
        assert_eq!(texts[3], "Check for updates…");
        assert_eq!(lines[3].id, "check-updates");
        assert_eq!(texts[4], "Releases page");
        assert_eq!(lines[4].id, "releases-page");
        assert_eq!(texts[5], "─");
        assert_eq!(texts[6], "z.ai GLM Coding Plan (Pro)");
        assert_eq!(texts[7], "   5-hour 78% left");
        assert_eq!(texts[8], "OpenCode Go — no reading");
        assert!(texts[9].contains("OPENCODE_GO_API_KEY"), "{}", texts[9]);
        assert_eq!(lines.last().unwrap().id, "quit");
        assert!(lines.last().unwrap().enabled);

        let empty = menu_lines(&[], None, &State::Unknown);
        let hint = empty
            .iter()
            .find(|l| l.text.contains("No providers configured"))
            .unwrap_or_else(|| panic!("{empty:?}"));
        assert!(
            hint.text.contains("OPENCODE_GO_API_KEY, ZAI_API_KEY"),
            "{}",
            hint.text
        );
        assert!(!hint.enabled);
    }

    #[test]
    fn menu_update_group_follows_the_updater_state() {
        let group = |state: &State| {
            menu_lines(&[], None, state)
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
        let available = group(&State::Available("0.1.1".into()));
        assert_eq!(
            available,
            vec![
                ("check-updates", "Check for updates…".into(), true),
                ("install-update", "Install update v0.1.1".into(), true),
                (
                    "",
                    format!("   v0.1.1 available (running v{})", update::CURRENT),
                    false
                ),
                ("releases-page", "Releases page".into(), true),
            ]
        );
        assert!(!group(&State::Checking)[0].2, "no re-check while checking");
        let installing = group(&State::Installing("0.1.1".into()));
        assert!(
            !installing[0].2 && !installing[1].2,
            "nothing to click while installing"
        );
        assert_eq!(installing[1].1, "Installing v0.1.1…");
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
        fn get(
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
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../crates/usage-core/fixtures/zai_quota_intl.json"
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
}
