//! Everything below the shell: config + keys → jobs → [`Scheduler`], plus the
//! strings the tray shows. No Tauri types here, so it builds and is tested on
//! every host.

use std::path::PathBuf;
use std::time::Duration;

use usage_core::config::Config;
use usage_core::http::UreqHttp;
use usage_core::model::Usage;
use usage_core::providers::build_jobs;
use usage_core::scheduler::Scheduler;
use usage_core::secrets::KeyringStore;
use usage_core::Result;

/// How often the shell looks for new readings to push to the panel/tray.
pub const UI_TICK: Duration = Duration::from_secs(1);

pub struct Host {
    pub config_path: PathBuf,
    pub scheduler: Scheduler,
    /// Why providers could not be polled at all (bad config, credential store
    /// down). Shown in the tray/panel instead of crashing at startup.
    pub startup_error: Option<String>,
}

impl Host {
    /// Starts polling; never fails — a startup problem becomes
    /// `startup_error` and an empty scheduler.
    pub fn start() -> Host {
        match Host::try_start() {
            Ok(host) => host,
            Err(e) => Host {
                config_path: Config::default_path()
                    .unwrap_or_else(|_| PathBuf::from("config.toml")),
                scheduler: Scheduler::start(Vec::new()).expect("no jobs"),
                startup_error: Some(e.to_string()),
            },
        }
    }

    pub fn try_start() -> Result<Host> {
        let config_path = Config::default_path()?;
        let config = Config::load(&config_path)?;
        let http = UreqHttp::shared()?;
        let jobs = build_jobs(&config, &KeyringStore, http, None)?;
        Ok(Host {
            config_path,
            scheduler: Scheduler::start(jobs)?,
            startup_error: None,
        })
    }

    pub fn readings(&self) -> Vec<Usage> {
        self.scheduler.readings()
    }

    pub fn refresh(&self) {
        self.scheduler.refresh();
    }

    /// True when every provider has answered at least once (or `timeout`).
    pub fn wait_first_round(&self, timeout: Duration) -> bool {
        self.scheduler.wait_first_round(timeout)
    }
}

/// One tray menu entry: id (empty for informational lines), text, enabled.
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
        return "MaxTokens — no providers configured (maxtokens login <provider>)".to_string();
    }
    let parts: Vec<String> = readings.iter().map(provider_headline).collect();
    truncate(format!("MaxTokens — {}", parts.join(" · ")))
}

fn provider_headline(u: &Usage) -> String {
    if u.windows.is_empty() {
        let reason = match &u.error {
            Some(e) if e.contains("no API key stored") => "no key".to_string(),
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

/// Shorter names for the tray: "GLM Coding Plan (China)" → "GLM CN".
fn short_name(u: &Usage) -> &str {
    match u.provider_id() {
        "zai-cn" => "GLM CN",
        "zai" => "z.ai",
        other => other,
    }
}

/// Menu: actions, then one summary line per provider (plus its error), then quit.
pub fn menu_lines(readings: &[Usage], startup_error: Option<&str>) -> Vec<MenuLine> {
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
    if let Some(e) = startup_error {
        lines.push(MenuLine {
            id: "",
            text: truncate(format!("⚠ {e}")),
            enabled: false,
        });
    }
    if readings.is_empty() && startup_error.is_none() {
        lines.push(MenuLine {
            id: "",
            text: "No providers configured — run: maxtokens login <provider>".into(),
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
    use usage_core::model::{Provider, QuotaWindow, Scope};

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
            reading(Provider::ZaiCn, &[]),
            reading(Provider::OpenCodeGo, &[("weekly", "Weekly", 100.0)]),
        ];
        let tip = tooltip(&readings, None);
        assert_eq!(
            tip,
            "MaxTokens — z.ai 20% left · GLM CN waiting… · opencode-go Weekly limited"
        );
        assert_eq!(
            tooltip(&[], None),
            "MaxTokens — no providers configured (maxtokens login <provider>)"
        );
        assert!(tooltip(&readings, Some("config: bad")).starts_with("MaxTokens — config: bad"));
    }

    #[test]
    fn menu_lists_actions_then_providers() {
        let mut readings = vec![reading(Provider::Zai, &[("five-hour", "5-hour", 22.0)])];
        readings[0].plan = Some("Pro".into());
        let mut cn = reading(Provider::ZaiCn, &[]);
        cn.fetched_at = None;
        cn.error = Some("zai-cn: no API key stored. Run `maxtokens login zai-cn`".into());
        readings.push(cn);
        let lines = menu_lines(&readings, None);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts[0], "Open MaxTokens");
        assert_eq!(lines[0].id, "toggle");
        assert_eq!(texts[1], "Refresh now");
        assert_eq!(texts[3], "z.ai GLM Coding Plan (Pro)");
        assert_eq!(texts[4], "   5-hour 78% left");
        assert_eq!(texts[5], "GLM Coding Plan (China) — no reading");
        assert!(texts[6].contains("maxtokens login zai-cn"), "{}", texts[6]);
        assert_eq!(lines.last().unwrap().id, "quit");
        assert!(lines.last().unwrap().enabled);

        let empty = menu_lines(&[], None);
        assert!(empty
            .iter()
            .any(|l| l.text.contains("No providers configured")));
    }

    #[test]
    fn truncate_keeps_a_tail_marker() {
        let long = "x".repeat(200);
        let t = truncate(long);
        assert_eq!(t.chars().count(), 120);
        assert!(t.ends_with('…'));
        assert_eq!(truncate("short".into()), "short");
    }
}
