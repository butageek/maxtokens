//! Formatting for the flyout, ported one-for-one from the React app's
//! `ui/src/lib/format.ts` (same strings, same thresholds, same rounding).
//!
//! The GPUI views own colour and layout; these helpers own *text*. Keeping them
//! here means the countdown, freshness and error-line rules are unit-tested
//! without a window, a GPU or a network.

use chrono::{DateTime, Local, Utc};
use usage_core::model::{QuotaWindow, Usage};

use crate::prefs::Metric;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const DAY_SECS: i64 = DAY / 1000;
const HOUR_SECS: i64 = HOUR / 1000;

/// `2h 13m`, `4d 2h`, `5m`, `now` until a reset — or `None` when there is no
/// reset time. Rounds to whole seconds like the React code.
pub fn countdown(resets_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Option<String> {
    let at = resets_at?;
    let secs = (at - now).num_milliseconds() as f64 / 1000.0;
    let secs = secs.round() as i64;
    if secs <= 0 {
        return Some("now".into());
    }
    let days = secs / DAY_SECS;
    let hours = (secs % DAY_SECS) / HOUR_SECS;
    let minutes = (secs % HOUR_SECS) / 60;
    Some(if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    })
}

/// [`countdown`] over an RFC 3339 string: a null or unparseable stamp has no
/// countdown (the React test's `'garbage'` vector).
pub fn countdown_iso(resets_at: Option<&str>, now: DateTime<Utc>) -> Option<String> {
    let at = resets_at.and_then(parse_iso)?;
    countdown(Some(at), now)
}

/// Parses an RFC 3339 timestamp as UTC; `None` for anything else.
pub fn parse_iso(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

/// `12s ago`, `5m ago` — or `None` when never fetched. Never negative: a clock
/// skew that puts the fetch in the future reads `0s ago`.
pub fn fetched_ago(fetched_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Option<String> {
    let at = fetched_at?;
    let secs = ((now - at).num_milliseconds() as f64 / 1000.0).round() as i64;
    let secs = secs.max(0);
    Some(if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    })
}

/// Stale once the reading is older than twice its interval. A never-fetched
/// reading is not stale (it is "waiting").
pub fn is_stale(usage: &Usage, now: DateTime<Utc>) -> bool {
    let Some(at) = usage.fetched_at else {
        return false;
    };
    (now - at).num_milliseconds() >= 2 * usage.interval_secs as i64 * 1000
}

/// Whether a window is exhausted (the provider says so, or nothing is left).
pub fn is_limited(window: &QuotaWindow) -> bool {
    window.is_limited()
}

/// Colour bucket for a bar: plenty left / getting low / nearly out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Danger,
}

pub fn tone(window: &QuotaWindow) -> Tone {
    if is_limited(window) || window.remaining_percent < 10.0 {
        Tone::Danger
    } else if window.remaining_percent < 30.0 {
        Tone::Warn
    } else {
        Tone::Ok
    }
}

/// The header's status dot for a provider: red when it never answered, grey
/// while it has not yet, amber when the latest fetch failed or the reading is
/// stale or a window runs low, green otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotStatus {
    Ok,
    Warn,
    Error,
    Waiting,
}

pub fn dot_status(usage: &Usage, now: DateTime<Utc>) -> DotStatus {
    if usage.fetched_at.is_none() {
        return if usage.error.is_some() {
            DotStatus::Error
        } else {
            DotStatus::Waiting
        };
    }
    if usage.error.is_some() || is_stale(usage, now) {
        return DotStatus::Warn;
    }
    if usage.windows.iter().any(|w| tone(w) != Tone::Ok) {
        return DotStatus::Warn;
    }
    DotStatus::Ok
}

/// The dot in words (tooltips).
pub fn dot_label(status: DotStatus) -> &'static str {
    match status {
        DotStatus::Ok => "up to date",
        DotStatus::Warn => "attention",
        DotStatus::Error => "error",
        DotStatus::Waiting => "waiting",
    }
}

/// `"12k / 20k credits"`, `"1.8k / 4k calls"` — or `None` when the provider
/// reports only a percentage.
pub fn amount(window: &QuotaWindow) -> Option<String> {
    let amount = window.amount.as_ref()?;
    Some(format!(
        "{} / {} {}",
        compact(amount.used),
        compact(amount.total),
        amount.unit
    ))
}

/// Human compact number: `950`, `1.8k`, `12k`, `2.5M`.
pub fn compact(n: f64) -> String {
    if n >= 1_000_000.0 {
        format!("{}M", trim(n / 1_000_000.0))
    } else if n >= 1_000.0 {
        format!("{}k", trim(n / 1_000.0))
    } else {
        format!("{}", n.round())
    }
}

fn trim(n: f64) -> String {
    let s = if n < 10.0 {
        format!("{n:.1}")
    } else {
        format!("{n:.0}")
    };
    s.trim_end_matches(".0").to_string()
}

/// The worst window of a provider — the one to put in a tooltip.
pub fn tightest(usage: &Usage) -> Option<&QuotaWindow> {
    usage.windows.iter().reduce(|worst, w| {
        if w.remaining_percent < worst.remaining_percent {
            w
        } else {
            worst
        }
    })
}

/// `"5-hour 78% left · Weekly LIMITED · MCP monthly 55%"` (matches
/// `usage_core::summarize`).
pub fn summarize(usage: &Usage) -> String {
    if usage.windows.is_empty() {
        return if usage.error.is_some() {
            "no reading".into()
        } else {
            "no data".into()
        };
    }
    usage
        .windows
        .iter()
        .map(|w| {
            if is_limited(w) {
                format!("{} LIMITED", w.label)
            } else {
                format!("{} {}% left", w.label, w.remaining_percent.round())
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// An error message for the flyout's one-liner: any URL shrinks to its host
/// ("HTTP 503 from https://opencode.ai/inference/go/v1/usage: upstream
/// unavailable" → "HTTP 503 from opencode.ai: upstream unavailable"). The path
/// is noise at 312 px; the full text stays a tooltip away.
pub fn short_error(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let Some(rel) = text[i..].find("http") else {
            out.push_str(&text[i..]);
            break;
        };
        let start = i + rel;
        out.push_str(&text[i..start]);
        let after = &text[start..];
        let scheme_len = if after.starts_with("https://") {
            8
        } else if after.starts_with("http://") {
            7
        } else {
            out.push('h');
            i = start + 1;
            continue;
        };
        let host_start = start + scheme_len;
        let is_stop = |ch: char| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    ',' | ';' | ':' | '(' | ')' | '[' | ']' | '{' | '}' | '?' | '#' | '"' | '\''
                )
        };
        // The host ends at the path, a stop character or whitespace; the whole
        // URL (host + any path segments) ends at the first stop character, as
        // the React regex did.
        let mut host_end = host_start;
        for (offset, ch) in text[host_start..].char_indices() {
            if ch == '/' || is_stop(ch) {
                break;
            }
            host_end = host_start + offset + ch.len_utf8();
        }
        let mut url_end = host_start;
        for (offset, ch) in text[host_start..].char_indices() {
            if is_stop(ch) {
                break;
            }
            url_end = host_start + offset + ch.len_utf8();
        }
        if host_end > host_start {
            out.push_str(&text[host_start..host_end]);
            i = url_end;
        } else {
            out.push_str(&text[start..host_start]);
            i = host_start;
        }
    }
    out
}

/// Local time (`"Nov 21, 14:05"`) for a reset stamp's tooltip.
pub fn clock(iso: Option<DateTime<Utc>>) -> Option<String> {
    let at = iso?;
    let local = at.with_timezone(&Local);
    Some(local.format("%b %-d, %H:%M").to_string())
}

/// Human-friendly age for detail headers: "just now" under 30 s, else
/// [`fetched_ago`].
pub fn updated_phrase(fetched_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Option<String> {
    let at = fetched_at?;
    let secs = ((now - at).num_milliseconds() as f64 / 1000.0)
        .round()
        .max(0.0);
    if secs < 30.0 {
        Some("just now".into())
    } else {
        fetched_ago(Some(at), now)
    }
}

/// Percentage value for a quota window according to the chosen metric.
pub fn window_percent(window: &QuotaWindow, metric: Metric) -> f64 {
    match metric {
        Metric::Left => window.remaining_percent,
        Metric::Used => window.used_percent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};
    use usage_core::model::{Provider, Scope, WindowStatus};

    const MINUTE_MS: i64 = 60_000;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 21, 14, 3, 0).unwrap()
    }

    fn at(offset_ms: i64) -> DateTime<Utc> {
        now() + Duration::milliseconds(offset_ms)
    }

    fn iso(offset_ms: i64) -> String {
        at(offset_ms).to_rfc3339()
    }

    fn window(remaining: f64, _used: f64) -> QuotaWindow {
        QuotaWindow::new("five-hour", "5-hour", 100.0 - remaining, Scope::Shared)
    }

    fn usage() -> Usage {
        Usage {
            provider: Provider::Zai,
            name: "z.ai GLM Coding Plan".into(),
            plan: None,
            interval_secs: 300,
            fetched_at: None,
            windows: Vec::new(),
            error: None,
        }
    }

    #[test]
    fn countdown_is_compact_and_never_negative() {
        // The exact vectors from ui/src/lib/format.test.ts.
        assert_eq!(countdown(None, now()), None);
        assert_eq!(countdown_iso(Some("garbage"), now()), None);
        assert_eq!(countdown(Some(at(-5_000)), now()).as_deref(), Some("now"));
        assert_eq!(
            countdown(Some(at(5 * MINUTE_MS)), now()).as_deref(),
            Some("5m")
        );
        assert_eq!(
            countdown(
                Some(at(2 * 60 * MINUTE_MS + 13 * MINUTE_MS + 30_000)),
                now()
            )
            .as_deref(),
            Some("2h 13m")
        );
        assert_eq!(
            countdown(
                Some(at(4 * 24 * 60 * MINUTE_MS + 2 * 60 * MINUTE_MS)),
                now()
            )
            .as_deref(),
            Some("4d 2h")
        );
        assert_eq!(
            countdown(Some(at(24 * 60 * MINUTE_MS)), now()).as_deref(),
            Some("1d 0h")
        );
        // The string form goes through the same parser as a provider stamp.
        assert_eq!(
            countdown_iso(Some(&iso(5 * MINUTE_MS)), now()).as_deref(),
            Some("5m")
        );
    }

    #[test]
    fn fetched_ago_is_coarse_and_never_negative() {
        assert_eq!(fetched_ago(None, now()), None);
        assert_eq!(
            fetched_ago(Some(at(-12_000)), now()).as_deref(),
            Some("12s ago")
        );
        assert_eq!(
            fetched_ago(Some(at(-5 * MINUTE_MS)), now()).as_deref(),
            Some("5m ago")
        );
        assert_eq!(
            fetched_ago(Some(at(-3 * 60 * MINUTE_MS - 59_000)), now()).as_deref(),
            Some("3h ago")
        );
        assert_eq!(
            fetched_ago(Some(at(30_000)), now()).as_deref(),
            Some("0s ago")
        );
    }

    #[test]
    fn stale_means_older_than_twice_the_interval_and_never_fetched_is_not_stale() {
        assert!(!is_stale(&usage(), now()));
        let mut u = usage();
        u.fetched_at = Some(at(-599_000));
        assert!(!is_stale(&u, now()));
        u.fetched_at = Some(at(-600_000));
        assert!(is_stale(&u, now()));
        u.interval_secs = 60;
        u.fetched_at = Some(at(-600_000));
        assert!(is_stale(&u, now()));
    }

    #[test]
    fn tone_compact_and_summarize() {
        assert_eq!(tone(&window(50.0, 50.0)), Tone::Ok);
        assert_eq!(tone(&window(20.0, 80.0)), Tone::Warn);
        assert_eq!(tone(&window(5.0, 95.0)), Tone::Danger);
        let mut limited = window(80.0, 20.0);
        limited.status = WindowStatus::RateLimited;
        assert_eq!(tone(&limited), Tone::Danger);
        assert_eq!(compact(950.0), "950");
        assert_eq!(compact(1_828.0), "1.8k");
        assert_eq!(compact(12_000.0), "12k");
        assert_eq!(compact(2_500_000.0), "2.5M");

        let mut full = usage();
        full.windows = vec![window(78.4, 21.6), {
            let mut w = window(0.0, 100.0);
            w.id = "weekly".into();
            w.label = "Weekly".into();
            w.status = WindowStatus::RateLimited;
            w
        }];
        assert_eq!(summarize(&full), "5-hour 78% left · Weekly LIMITED");
        let mut errored = usage();
        errored.error = Some("x".into());
        assert_eq!(summarize(&errored), "no reading");
    }

    #[test]
    fn the_status_dot_follows_the_reading() {
        let fresh = at(-12_000);
        let mut good = usage();
        good.fetched_at = Some(fresh);
        good.windows = vec![window(78.0, 22.0)];
        assert_eq!(dot_status(&usage(), now()), DotStatus::Waiting);
        let mut never = usage();
        never.error = Some("x".into());
        assert_eq!(dot_status(&never, now()), DotStatus::Error);
        assert_eq!(dot_status(&good, now()), DotStatus::Ok);
        let mut failed = good.clone();
        failed.error = Some("HTTP 503".into());
        assert_eq!(dot_status(&failed, now()), DotStatus::Warn);
        let mut stale = good.clone();
        stale.fetched_at = Some(at(-11 * MINUTE_MS));
        assert_eq!(dot_status(&stale, now()), DotStatus::Warn);
        let mut low = good.clone();
        low.windows = vec![window(25.0, 75.0)];
        assert_eq!(dot_status(&low, now()), DotStatus::Warn);
        let mut answered_empty = good.clone();
        answered_empty.windows.clear();
        assert_eq!(dot_status(&answered_empty, now()), DotStatus::Ok);
        assert_eq!(dot_label(DotStatus::Ok), "up to date");
        assert_eq!(dot_label(DotStatus::Waiting), "waiting");
    }

    #[test]
    fn short_error_shrinks_urls_to_their_host() {
        assert_eq!(
            short_error(
                "HTTP 503 from https://opencode.ai/inference/go/v1/usage: upstream unavailable"
            ),
            "HTTP 503 from opencode.ai: upstream unavailable"
        );
        assert_eq!(
            short_error("zai: the API key was rejected (HTTP 401)"),
            "zai: the API key was rejected (HTTP 401)"
        );
        assert_eq!(
            short_error("no key for zai: set ZAI_API_KEY"),
            "no key for zai: set ZAI_API_KEY"
        );
        assert_eq!(
            short_error("could not reach https://api.z.ai (see https://example.com/a/b)."),
            "could not reach api.z.ai (see example.com)."
        );
        assert_eq!(short_error("http is not a link"), "http is not a link");
    }

    #[test]
    fn updated_phrase_shows_just_now_under_30s_and_delegates_after() {
        assert_eq!(updated_phrase(None, now()), None);
        assert_eq!(
            updated_phrase(Some(at(-12_000)), now()).as_deref(),
            Some("just now")
        );
        assert_eq!(
            updated_phrase(Some(at(5_000)), now()).as_deref(),
            Some("just now")
        );
        assert_eq!(
            updated_phrase(Some(at(-45_000)), now()).as_deref(),
            Some("45s ago")
        );
        assert_eq!(
            updated_phrase(Some(at(-5 * MINUTE_MS)), now()).as_deref(),
            Some("5m ago")
        );
    }

    #[test]
    fn window_percent_returns_remaining_or_used_by_metric() {
        let w = QuotaWindow::new("five-hour", "5-hour", 22.0, Scope::Shared);
        assert_eq!(window_percent(&w, Metric::Left), 78.0);
        assert_eq!(window_percent(&w, Metric::Used), 22.0);
    }

    #[test]
    fn amount_and_tightest_are_what_the_detail_view_shows() {
        let mut w = QuotaWindow::new("weekly", "Weekly", 10.0, Scope::Shared)
            .amount(12_000.0, 20_000.0, "credits");
        assert_eq!(amount(&w).as_deref(), Some("12k / 20k credits"));
        w.amount = None;
        assert_eq!(amount(&w), None);
        let mut u = usage();
        u.windows = vec![
            QuotaWindow::new("a", "A", 10.0, Scope::Shared),
            QuotaWindow::new("b", "B", 60.0, Scope::Shared),
        ];
        assert_eq!(tightest(&u).map(|w| w.id.as_str()), Some("b"));
    }

    #[test]
    fn clock_formats_a_local_stamp() {
        // Not locale-sensitive in the way Intl is, but it must not panic and
        // must keep the month/day/hour/minute shape.
        let stamp = clock(Some(now())).unwrap();
        assert!(stamp.contains(", "), "{stamp}");
        assert_eq!(clock(None), None);
    }
}
