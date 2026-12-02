//! Terminal rendering: the one-line-per-provider table and the countdown
//! strings. Pure functions over [`Usage`], unit-tested; no I/O here.
//!
//! ```text
//! PROVIDER       5-HOUR        WEEKLY          MONTHLY        STATUS
//! zai            78% (2h13m)   75% (4d02h)     MCP 55%        ok
//! opencode-go    70% (1h05m)   LIMITED (2d)    50% (20d)      stale
//! ```

use chrono::{DateTime, Utc};
use usage_core::model::{QuotaWindow, Usage};

/// Columns: (header, ids that fill it). `monthly` covers both the plain
/// monthly meter and z.ai's MCP monthly allowance.
const COLUMNS: [(&str, &[&str]); 3] = [
    ("5-HOUR", &["five-hour", "rolling"]),
    ("WEEKLY", &["weekly"]),
    ("MONTHLY", &["monthly", "mcp"]),
];

/// `2h13m`, `4d02h`, `5m`, `now` — or `—` when there is nothing to count to.
pub fn countdown(resets_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    let Some(at) = resets_at else {
        return "—".into();
    };
    let diff = at - now;
    if diff <= chrono::Duration::zero() {
        return "now".into();
    }
    let secs = diff.num_seconds();
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (hours, rem) = (rem / 3_600, rem % 3_600);
    let minutes = rem / 60;
    match (days, hours) {
        (d, _) if d > 0 => format!("{d}d{hours:02}h"),
        (_, h) if h > 0 => format!("{h}h{minutes:02}m"),
        _ => format!("{minutes}m"),
    }
}

/// `12s`, `5m`, `3h`, `2d` — how old a reading is.
pub fn ago(secs: i64) -> String {
    match secs {
        s if s < 60 => format!("{s}s"),
        s if s < 3_600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3_600),
        s => format!("{}d", s / 86_400),
    }
}

/// `"78% (2h13m)"`, `"LIMITED (2d)"`, `"MCP 55%"` for the monthly tool
/// allowance, `"—"` when the provider has no such window.
fn cell(window: Option<&QuotaWindow>, now: DateTime<Utc>) -> String {
    match window {
        None => "—".into(),
        Some(w) => {
            let left = w.remaining_percent.round() as i64;
            let prefix = if w.id == "mcp" {
                "MCP ".to_string()
            } else {
                String::new()
            };
            let state = if w.is_limited() {
                "LIMITED".to_string()
            } else {
                format!("{prefix}{left}%")
            };
            match w.resets_at {
                Some(_) => format!("{state} ({})", countdown(w.resets_at, now)),
                None => state, // e.g. the monthly tool allowance carries no reset stamp
            }
        }
    }
}

/// The table: header line, one line per provider, then error lines.
pub fn table(usages: &[Usage], now: DateTime<Utc>) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for u in usages {
        let mut row = vec![u.provider_id().to_string()];
        for (_, ids) in COLUMNS {
            let window = u.windows.iter().find(|w| ids.contains(&w.id.as_str()));
            row.push(cell(window, now));
        }
        // Windows that do not fit a column ("18h window", "Quota", …) get a tail column.
        let extras: Vec<String> = u
            .windows
            .iter()
            .filter(|w| !COLUMNS.iter().any(|(_, ids)| ids.contains(&w.id.as_str())))
            .map(|w| {
                let left = w.remaining_percent.round() as i64;
                format!("{} {left}%", w.label)
            })
            .collect();
        row.push(if extras.is_empty() {
            "—".into()
        } else {
            extras.join(", ")
        });
        row.push(status(u, now));
        rows.push(row);
    }
    let headers = ["PROVIDER", "5-HOUR", "WEEKLY", "MONTHLY", "OTHER", "STATUS"];
    let widths: Vec<usize> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            rows.iter()
                .map(|r| r[i].chars().count())
                .max()
                .unwrap_or(0)
                .max(h.chars().count())
        })
        .collect();
    let mut out = String::new();
    push_row(
        &mut out,
        &headers.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        &widths,
    );
    for row in &rows {
        push_row(&mut out, row, &widths);
    }
    let errors: Vec<String> = usages
        .iter()
        .filter_map(|u| {
            u.error
                .as_ref()
                .map(|e| format!("  {}: {e}", u.provider_id()))
        })
        .collect();
    if !errors.is_empty() {
        out.push_str("Errors:\n");
        for e in errors {
            out.push_str(&e);
            out.push('\n');
        }
    }
    out
}

fn status(u: &Usage, now: DateTime<Utc>) -> String {
    match (u.error.as_deref(), u.fetched_at) {
        (Some(_), None) => "error".into(),
        (Some(_), Some(_)) if u.is_stale(now) => "stale+error".into(),
        (Some(_), Some(_)) => "last good".into(),
        (None, Some(f)) if u.is_stale(now) => format!("stale ({})", ago((now - f).num_seconds())),
        (None, Some(f)) => ago((now - f).num_seconds()),
        (None, None) => "waiting".into(),
    }
}

fn push_row(out: &mut String, cells: &[String], widths: &[usize]) {
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            out.push_str("  ");
        }
        let pad = widths[i].saturating_sub(cell.chars().count());
        out.push_str(cell);
        if i + 1 < cells.len() {
            out.extend(std::iter::repeat_n(' ', pad));
        }
    }
    out.push('\n');
}

/// `"2026-11-21 14:03 UTC"` for the watch header.
pub fn stamp(now: DateTime<Utc>) -> String {
    now.format("%Y-%m-%d %H:%M UTC").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use usage_core::model::{Provider, Scope, WindowStatus};

    fn now() -> DateTime<Utc> {
        chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 11, 21, 14, 3, 0).unwrap()
    }

    fn usage(provider: Provider, windows: Vec<QuotaWindow>) -> Usage {
        Usage {
            windows,
            ..Usage::empty(provider, Duration::from_secs(60))
        }
    }

    #[test]
    fn countdown_picks_units() {
        let n = now();
        assert_eq!(countdown(None, n), "—");
        assert_eq!(countdown(Some(n), n), "now");
        assert_eq!(countdown(Some(n - chrono::Duration::seconds(5)), n), "now");
        assert_eq!(countdown(Some(n + chrono::Duration::minutes(5)), n), "5m");
        assert_eq!(
            countdown(Some(n + chrono::Duration::minutes(2 * 60 + 13)), n),
            "2h13m"
        );
        assert_eq!(
            countdown(
                Some(n + chrono::Duration::days(4) + chrono::Duration::hours(2)),
                n
            ),
            "4d02h"
        );
    }

    #[test]
    fn ago_is_coarse() {
        assert_eq!(ago(12), "12s");
        assert_eq!(ago(5 * 60), "5m");
        assert_eq!(ago(3 * 3_600 + 59), "3h");
        assert_eq!(ago(2 * 86_400), "2d");
    }

    #[test]
    fn table_one_line_per_provider() {
        let n = now();
        let mut zai = usage(
            Provider::Zai,
            vec![
                QuotaWindow::new("five-hour", "5-hour", 22.0, Scope::Shared)
                    .resets_at(Some(n + chrono::Duration::minutes(133))),
                QuotaWindow::new("weekly", "Weekly", 25.0, Scope::Shared).resets_at(Some(
                    n + chrono::Duration::days(4) + chrono::Duration::hours(2),
                )),
                QuotaWindow::new("mcp", "MCP monthly", 45.0, Scope::Tools),
            ],
        );
        zai.fetched_at = Some(n - chrono::Duration::seconds(3));
        let mut go = usage(
            Provider::OpenCodeGo,
            vec![
                QuotaWindow::new("rolling", "5-hour", 30.0, Scope::Shared)
                    .resets_at(Some(n + chrono::Duration::minutes(65))),
                QuotaWindow::new("weekly", "Weekly", 100.0, Scope::Shared)
                    .resets_at(Some(n + chrono::Duration::days(2)))
                    .status(WindowStatus::RateLimited),
                QuotaWindow::new("monthly", "Monthly", 50.0, Scope::Shared)
                    .resets_at(Some(n + chrono::Duration::days(20))),
            ],
        );
        go.fetched_at = Some(n - chrono::Duration::seconds(121));
        // A second OpenCode Go reading: the OTHER column, an error line and "last good".
        let mut other = usage(
            Provider::OpenCodeGo,
            vec![QuotaWindow::new(
                "window-2",
                "18h window",
                5.0,
                Scope::Shared,
            )],
        );
        other.error = Some(
            "opencode-go: no API key set. Set the OPENCODE_GO_API_KEY environment variable".into(),
        );
        other.fetched_at = Some(n - chrono::Duration::seconds(10));

        let out = table(&[zai, go, other], n);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 6, "{out}");
        assert_eq!(
            lines[0],
            "PROVIDER     5-HOUR       WEEKLY           MONTHLY       OTHER           STATUS"
        );
        assert_eq!(
            lines[1],
            "zai          78% (2h13m)  75% (4d02h)      MCP 55%       —               3s"
        );
        assert_eq!(
            lines[2],
            "opencode-go  70% (1h05m)  LIMITED (2d00h)  50% (20d00h)  —               stale (2m)"
        );
        assert_eq!(
            lines[3],
            "opencode-go  —            —                —             18h window 95%  last good"
        );
        assert_eq!(lines[4], "Errors:");
        assert!(
            lines[5].starts_with("  opencode-go: opencode-go: no API key set"),
            "{out}"
        );
    }

    #[test]
    fn status_words() {
        let n = now();
        let mut u = usage(Provider::Zai, vec![]);
        assert_eq!(status(&u, n), "waiting");
        u.error = Some("boom".into());
        assert_eq!(status(&u, n), "error");
        u.fetched_at = Some(n - chrono::Duration::seconds(30));
        assert_eq!(status(&u, n), "last good");
        u.fetched_at = Some(n - chrono::Duration::seconds(300));
        assert_eq!(status(&u, n), "stale+error");
        u.error = None;
        assert_eq!(status(&u, n), "stale (5m)");
        assert_eq!(stamp(n), "2026-11-21 14:03 UTC");
    }
}
