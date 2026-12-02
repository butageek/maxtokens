//! Everything below the shell: environment keys → jobs → [`Scheduler`], plus
//! the strings the tray shows. No Tauri types here, so it is unit-tested on
//! every host that can build the crate.

use std::time::Duration;

use usage_core::http::UreqHttp;
use usage_core::keys;
use usage_core::model::{Provider, Usage};
use usage_core::providers::build_jobs;
use usage_core::scheduler::Scheduler;
use usage_core::Result;

use crate::update::{self, State};

/// How often the shell looks for new readings to push to the panel/tray.
pub const UI_TICK: Duration = Duration::from_secs(1);

pub struct Host {
    pub scheduler: Scheduler,
    /// Why providers could not be polled at all (the HTTP agent failed to
    /// build). Shown in the tray/panel instead of crashing at startup.
    pub startup_error: Option<String>,
}

impl Host {
    /// Starts polling; never fails — a startup problem becomes
    /// `startup_error` and an empty scheduler.
    pub fn start() -> Host {
        match Host::try_start() {
            Ok(host) => host,
            Err(e) => Host {
                scheduler: Scheduler::start(Vec::new()).expect("no jobs"),
                startup_error: Some(e.to_string()),
            },
        }
    }

    pub fn try_start() -> Result<Host> {
        let http = UreqHttp::shared()?;
        let jobs = build_jobs(http, None)?;
        Ok(Host {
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
        return "MaxTokens — no provider keys set (OPENCODE_GO_API_KEY, ZAI_API_KEY)".to_string();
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
            text: format!("No provider keys set — set one of: {vars}"),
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
            "MaxTokens — no provider keys set (OPENCODE_GO_API_KEY, ZAI_API_KEY)"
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
        assert!(empty
            .iter()
            .any(|l| l.text.contains("No provider keys set")));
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
}
