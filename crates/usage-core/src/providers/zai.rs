// z.ai GLM Coding Plan — `GET {base}/api/monitor/usage/quota/limit`.
//
// Undocumented but stable: it is what z.ai's own coding plugins call
// (github.com/zai-org/zai-coding-plugins, `glm-plan-usage`), on both sites:
// `https://api.z.ai` (international) and `https://open.bigmodel.cn` (China).
// Auth: the coding-plan API key as a Bearer token. TODO: verify with a real key
// after landing — z.ai's own plugin sends the raw key without `Bearer`, other
// clients send `Bearer`; the international site is reported to require it.
//
// Shape (hand-written, synthetic):
// { "code": 200, "success": true,
//   "data": { "level": "pro",
//             "limits": [ { "type": "TOKENS_LIMIT", "unit": 3, "number": 5,
//                            "percentage": 22, "nextResetTime": 1781448954156 },
//                          { "type": "TOKENS_LIMIT", "unit": 6, "number": 1,
//                            "percentage": 25, "nextResetTime": 1781967354156 },
//                          { "type": "TIME_LIMIT", "unit": 5, "number": 1, "usage": 4000,
//                            "currentValue": 1828, "remaining": 2172, "percentage": 45 } ] } }
//
// `data.limits[]` is one entry per window. `type` says what is metered:
// `TOKENS_LIMIT` (older) / `CREDIT_LIMIT` (newer credit-based plans) are the
// shared token pools, `TIME_LIMIT` is the monthly MCP / web-search allowance.
// A pool's window length is `number × unit`, with unit 1 = day, 3 = hour,
// 5 = minute, 6 = week — so (3, 5) and (5, 300) are both the 5-hour window and
// (6, 1) the weekly one. `percentage` is how much is USED; `nextResetTime` is
// epoch milliseconds (absent for the monthly tool allowance). A key without a
// plan answers `{"success":false,"code":500,"msg":"当前用户不存在coding plan"}`.
//
// The unit table, the (5, 1) sentinel for the tool allowance and the two-site
// layout follow TokenBar's MIT-licensed Dart implementation
// (github.com/lwh0630/TokenBar, `quota_api_providers.dart`); re-implemented
// here, not copied.

use std::sync::Mutex;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::http::{self, Http, Request};
use crate::model::{clamp_percent, Provider, QuotaWindow, Scope};

pub const INTERNATIONAL_BASE_URL: &str = "https://api.z.ai";
pub const CHINA_BASE_URL: &str = "https://open.bigmodel.cn";
const QUOTA_PATH: &str = "/api/monitor/usage/quota/limit";

/// Minutes per `unit` value (unit 1 = day, 3 = hour, 5 = minute, 6 = week).
const UNIT_MINUTES: [(i64, i64); 4] = [(1, 1440), (3, 60), (5, 1), (6, 10080)];
const HOUR: i64 = 60;
const DAY: i64 = 24 * HOUR;
const FIVE_HOUR: i64 = 5 * HOUR;
const WEEK: i64 = 7 * DAY;
const MONTH: i64 = 30 * DAY;

/// Which z.ai site the key belongs to. The two have separate accounts and
/// keys, hence two provider ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    International,
    China,
}

impl Site {
    pub fn provider(self) -> Provider {
        match self {
            Site::International => Provider::Zai,
            Site::China => Provider::ZaiCn,
        }
    }

    pub fn base_url(self) -> &'static str {
        match self {
            Site::International => INTERNATIONAL_BASE_URL,
            Site::China => CHINA_BASE_URL,
        }
    }
}

pub struct Zai {
    site: Site,
    key: String,
    base_url: String,
    http: Box<dyn Http>,
    plan: Mutex<Option<String>>,
}

impl Zai {
    /// Production adapter: real transport, official site host.
    pub fn new(site: Site, key: impl Into<String>) -> Zai {
        Zai::with_http(
            site,
            key,
            site.base_url(),
            Box::new(crate::http::UreqHttp::default()),
        )
    }

    /// Adapter over an injected transport and base URL (tests, proxies).
    pub fn with_http(
        site: Site,
        key: impl Into<String>,
        base_url: &str,
        http: Box<dyn Http>,
    ) -> Zai {
        Zai {
            site,
            key: key.into(),
            base_url: base_url.trim_end_matches('/').to_string(),
            http,
            plan: Mutex::new(None),
        }
    }

    fn request(&self) -> Request {
        Request::get(format!("{}{QUOTA_PATH}", self.base_url))
            .bearer(&self.key)
            .header("Accept", "application/json")
            .header("Accept-Language", "en-US,en")
    }
}

impl crate::provider::Provider for Zai {
    fn id(&self) -> &str {
        self.site.provider().id()
    }

    fn usage(&self) -> Result<Vec<QuotaWindow>> {
        let provider = self.site.provider();
        let request = self.request();
        let response = http::send(self.http.as_ref(), provider, &request)?;
        let now = chrono::Utc::now();
        // z.ai explains account problems (no coding plan, …) in the body and does not
        // always pair them with a clean status, so look at the envelope first.
        let data = match (
            http::is_success(response.status),
            envelope(&response.body, provider),
        ) {
            (true, Envelope::Ok(data)) => data,
            (true, Envelope::NotJson(e)) => {
                return Err(Error::protocol(
                    provider.id(),
                    format!("cannot parse quota JSON: {e}"),
                ))
            }
            (false, Envelope::Failed(e)) if no_plan(&e) => return Err(e),
            (false, Envelope::Failed(_)) if matches!(response.status, 401 | 403) => {
                return Err(http::status_error(provider, &request, response));
            }
            (_, Envelope::Failed(e)) => return Err(e),
            (false, _) => return Err(http::status_error(provider, &request, response)),
        };
        let parsed = windows(provider, data, now)?;
        *self.plan.lock().unwrap() = parsed.plan;
        Ok(parsed.windows)
    }

    fn plan(&self) -> Option<String> {
        self.plan.lock().unwrap().clone()
    }
}

#[derive(Deserialize)]
struct Envelope_ {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    success: bool,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    data: Option<Data>,
}

#[derive(Deserialize, Default)]
struct Data {
    #[serde(default)]
    limits: Vec<Limit>,
    #[serde(default)]
    level: Option<String>,
    #[serde(default, rename = "planName")]
    plan_name: Option<String>,
}

#[derive(Deserialize)]
struct Limit {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    unit: Option<i64>,
    #[serde(default)]
    number: Option<i64>,
    #[serde(default)]
    percentage: Option<f64>,
    #[serde(default)]
    usage: Option<f64>,
    #[serde(default, rename = "currentValue")]
    current_value: Option<f64>,
    #[serde(default)]
    remaining: Option<f64>,
    /// Epoch milliseconds, but lenient: a numeric string, `0` or `null` also occur.
    #[serde(default, rename = "nextResetTime")]
    next_reset_time: Option<serde_json::Value>,
}

#[derive(Debug)]
pub struct Parsed {
    pub windows: Vec<QuotaWindow>,
    pub plan: Option<String>,
}

/// The body of a 2xx response as windows (what the parser tests exercise).
pub fn parse_quota(
    provider: Provider,
    body: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Parsed> {
    match envelope(body, provider) {
        Envelope::Ok(data) => windows(provider, data, now),
        Envelope::Failed(e) => Err(e),
        Envelope::NotJson(e) => Err(Error::protocol(
            provider.id(),
            format!("cannot parse quota JSON: {e}"),
        )),
    }
}

enum Envelope {
    Ok(Data),
    /// `success: false` (or a non-200 `code`): the body explains the failure.
    Failed(Error),
    NotJson(serde_json::Error),
}

const NO_PLAN: &str = "this key has no GLM Coding Plan (subscribe on z.ai or open.bigmodel.cn)";

fn no_plan(error: &Error) -> bool {
    matches!(error, Error::Protocol { message, .. } if message == NO_PLAN)
}

fn envelope(body: &str, provider: Provider) -> Envelope {
    let id = provider.id();
    let parsed: std::result::Result<Envelope_, serde_json::Error> = serde_json::from_str(body);
    match parsed {
        Ok(envelope) => {
            if !envelope.success || envelope.code.is_some_and(|c| c != 200) {
                let msg = envelope.msg.unwrap_or_default();
                let msg = msg.trim();
                let error = if msg.contains("coding plan") {
                    Error::protocol(id, NO_PLAN)
                } else {
                    Error::protocol(
                        id,
                        format!(
                            "quota API error (code {}): {}",
                            envelope.code.unwrap_or(0),
                            msg
                        ),
                    )
                };
                return Envelope::Failed(error);
            }
            match envelope.data {
                Some(data) => Envelope::Ok(data),
                None => Envelope::Failed(Error::protocol(id, "response has no data")),
            }
        }
        Err(e) => Envelope::NotJson(e),
    }
}

fn windows(provider: Provider, data: Data, now: chrono::DateTime<chrono::Utc>) -> Result<Parsed> {
    let id = provider.id();
    let mut keyed: Vec<(QuotaWindow, i64)> = Vec::new();
    for (index, limit) in data.limits.iter().enumerate() {
        if let Some(window) = limit_to_window(id, index, limit, now)? {
            keyed.push(window);
        }
    }
    if keyed.is_empty() {
        return Err(Error::protocol(id, "no usable limits in response"));
    }
    // Pools first, shortest window first; tool allowances last.
    keyed.sort_by(|a, b| {
        sort_key(&a.0.scope)
            .cmp(&sort_key(&b.0.scope))
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.0.id.cmp(&b.0.id))
    });
    // The same pool can appear twice (TOKENS_LIMIT in hours and CREDIT_LIMIT in
    // minutes both spell "5-hour"); keep one entry per (scope, window length),
    // preferring the copy that carries counters.
    let mut windows: Vec<(QuotaWindow, i64)> = Vec::new();
    for entry in keyed {
        match windows
            .iter_mut()
            .find(|(w, minutes)| w.scope == entry.0.scope && *minutes == entry.1)
        {
            Some(existing) if existing.0.amount.is_none() && entry.0.amount.is_some() => {
                *existing = entry
            }
            Some(_) => {}
            None => windows.push(entry),
        }
    }
    let plan = data.plan_name.or_else(|| data.level.map(capitalize));
    Ok(Parsed {
        windows: windows.into_iter().map(|(w, _)| w).collect(),
        plan,
    })
}

fn sort_key(scope: &Scope) -> u8 {
    match scope {
        Scope::Shared => 0,
        Scope::Tools => 1,
    }
}

fn capitalize(s: String) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => s,
    }
}

fn unit_minutes(unit: i64) -> Option<i64> {
    UNIT_MINUTES
        .iter()
        .find(|(u, _)| *u == unit)
        .map(|(_, m)| *m)
}

/// `id`, label, scope and the window length in minutes (`i64::MAX` when the
/// provider did not say) for one limit; `None` for limit types we don't know
/// (skipped, so a new kind upstream never breaks the reading).
fn classify(index: usize, limit: &Limit) -> Option<(String, String, Scope, i64)> {
    let minutes = match (limit.unit, limit.number) {
        (Some(u), Some(n)) if n > 0 => unit_minutes(u).map(|m| m * n),
        _ => None,
    };
    let named = match limit.kind.as_str() {
        "TOKENS_LIMIT" | "CREDIT_LIMIT" => match minutes {
            Some(m) if (m - FIVE_HOUR).abs() <= HOUR => {
                ("five-hour".into(), "5-hour".into(), Scope::Shared, m)
            }
            Some(m) if (m - WEEK).abs() <= DAY => {
                ("weekly".into(), "Weekly".into(), Scope::Shared, m)
            }
            Some(m) if (m - MONTH).abs() <= 2 * DAY => {
                ("monthly".into(), "Monthly".into(), Scope::Shared, m)
            }
            Some(m) if m < 2 * DAY => (
                format!("window-{index}"),
                format!("{}h window", m / HOUR),
                Scope::Shared,
                m,
            ),
            Some(m) => (
                format!("window-{index}"),
                format!("{}d window", m / DAY),
                Scope::Shared,
                m,
            ),
            None => ("quota".into(), "Quota".into(), Scope::Shared, i64::MAX),
        },
        "TIME_LIMIT" => {
            // The monthly MCP / web-search allowance is tagged (unit 5, number 1) —
            // "one minute" — a sentinel rather than a duration.
            let sentinel = matches!(
                (limit.unit, limit.number),
                (Some(5), Some(1)) | (None, _) | (_, None)
            );
            match (sentinel, minutes) {
                (false, Some(m)) if m >= DAY => (
                    format!("tools-{index}"),
                    format!("{}d tools", m / DAY),
                    Scope::Tools,
                    m,
                ),
                (false, Some(m)) => (
                    format!("tools-{index}"),
                    format!("{}h tools", m / HOUR),
                    Scope::Tools,
                    m,
                ),
                _ => ("mcp".into(), "MCP monthly".into(), Scope::Tools, MONTH),
            }
        }
        _ => return None,
    };
    Some(named)
}

fn limit_to_window(
    provider_id: &str,
    index: usize,
    limit: &Limit,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Option<(QuotaWindow, i64)>> {
    let Some((id, label, scope, minutes)) = classify(index, limit) else {
        return Ok(None);
    };
    let used = used_percent(limit).ok_or_else(|| {
        Error::protocol(
            provider_id,
            format!("limit `{}` has neither percentage nor counters", limit.kind),
        )
    })?;
    let mut resets_at = parse_reset(limit.next_reset_time.as_ref(), provider_id)?;
    if id == "five-hour" {
        if let Some(at) = resets_at {
            // A 5-hour window cannot reset more than ~5 hours ahead; a later
            // stamp means the window has not started yet (TokenBar's guard).
            if at > now + chrono::Duration::minutes(FIVE_HOUR + 1) {
                resets_at = None;
            }
        }
    }
    let mut window = QuotaWindow::new(&id, &label, used, scope).resets_at(resets_at);
    let total = limit.usage.filter(|t| *t > 0.0);
    let consumed = limit
        .current_value
        .or_else(|| limit.remaining.and_then(|r| total.map(|t| t - r)));
    if let (Some(total), Some(consumed)) = (total, consumed) {
        let unit = match limit.kind.as_str() {
            "CREDIT_LIMIT" => "credits",
            "TIME_LIMIT" => "calls",
            _ => "tokens",
        };
        window = window.amount(consumed.max(0.0), total, unit);
    }
    Ok(Some((window, minutes)))
}

fn used_percent(limit: &Limit) -> Option<f64> {
    if let Some(p) = limit.percentage {
        return Some(clamp_percent(p));
    }
    let total = limit.usage?;
    if total <= 0.0 {
        return None;
    }
    if let Some(current) = limit.current_value {
        return Some(clamp_percent(current / total * 100.0));
    }
    limit
        .remaining
        .map(|r| clamp_percent((total - r) / total * 100.0))
}

fn parse_reset(
    raw: Option<&serde_json::Value>,
    provider_id: &str,
) -> Result<Option<chrono::DateTime<chrono::Utc>>> {
    let millis = match raw {
        None | Some(serde_json::Value::Null) => return Ok(None),
        Some(serde_json::Value::Number(n)) => n.as_i64(),
        Some(serde_json::Value::String(s)) => {
            let s = s.trim();
            if s.is_empty() {
                return Ok(None);
            }
            match s.parse::<i64>() {
                Ok(n) => Some(n),
                Err(_) => {
                    return chrono::DateTime::parse_from_rfc3339(s)
                        .map(|dt| Some(dt.with_timezone(&chrono::Utc)))
                        .map_err(|e| {
                            Error::protocol(provider_id, format!("bad `nextResetTime` `{s}`: {e}"))
                        });
                }
            }
        }
        Some(other) => {
            return Err(Error::protocol(
                provider_id,
                format!("bad `nextResetTime` {other}"),
            ))
        }
    };
    match millis {
        None | Some(0) => Ok(None),
        // Some deployments send epoch seconds; below ~1973 in ms it must be seconds.
        Some(stamp) if stamp < 100_000_000_000 => Ok(chrono::DateTime::from_timestamp(stamp, 0)),
        Some(ms) => Ok(chrono::DateTime::from_timestamp_millis(ms)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::testing::MockHttp;
    use crate::model::Amount;
    use crate::provider::Provider as _;
    use chrono::{TimeZone, Utc};
    use std::sync::Arc;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    fn now() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 6, 14, 12, 0, 0).unwrap()
    }

    fn ms(v: i64) -> chrono::DateTime<Utc> {
        Utc.timestamp_millis_opt(v).unwrap()
    }

    fn ts(v: i64) -> chrono::DateTime<Utc> {
        Utc.timestamp_opt(v, 0).unwrap()
    }

    fn h(hours: i64) -> chrono::DateTime<Utc> {
        now() + chrono::Duration::hours(hours)
    }

    #[test]
    fn international_shape_gives_5h_weekly_and_mcp() {
        let parsed = parse_quota(Provider::Zai, &fixture("zai_quota_intl.json"), now()).unwrap();
        let ids: Vec<&str> = parsed.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["five-hour", "weekly", "mcp"]);
        let labels: Vec<&str> = parsed.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["5-hour", "Weekly", "MCP monthly"]);
        assert_eq!(parsed.plan.as_deref(), Some("Pro"), "level is capitalized");

        let five = &parsed.windows[0];
        assert_eq!((five.used_percent, five.remaining_percent), (22.0, 78.0));
        assert_eq!(five.scope, Scope::Shared);
        assert_eq!(
            five.resets_at,
            Some(ms(1781448954156)),
            "epoch millis → DateTime"
        );
        assert!(five.amount.is_none(), "no counters on this window");

        let weekly = &parsed.windows[1];
        assert_eq!(weekly.used_percent, 25.0);
        assert_eq!(weekly.scope, Scope::Shared);
        assert_eq!(weekly.resets_at, Some(ms(1781967354156)));

        let mcp = &parsed.windows[2];
        assert_eq!(mcp.scope, Scope::Tools);
        assert_eq!(
            mcp.resets_at, None,
            "monthly tool allowance has no reset stamp"
        );
        assert_eq!(
            mcp.amount,
            Some(Amount {
                used: 1828.0,
                total: 4000.0,
                unit: "calls".into()
            })
        );
        assert_eq!(mcp.used_percent, 45.0, "percentage wins over counters");
    }

    #[test]
    fn credit_limits_and_minute_units_are_recognized() {
        let parsed = parse_quota(Provider::Zai, &fixture("zai_quota_cn.json"), now()).unwrap();
        let ids: Vec<&str> = parsed.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(
            ids,
            ["five-hour", "weekly"],
            "(5, 300) minutes is the 5-hour window; shortest first"
        );
        let five = &parsed.windows[0];
        assert_eq!(
            five.amount,
            Some(Amount {
                used: 1200.0,
                total: 2000.0,
                unit: "credits".into()
            })
        );
        assert_eq!(five.used_percent, 60.0);
        let weekly = &parsed.windows[1];
        assert_eq!(weekly.used_percent, 100.0, "percentages above 100 clamp");
        assert_eq!(weekly.remaining_percent, 0.0);
        assert!(weekly.is_limited());
        assert_eq!(
            parsed.plan.as_deref(),
            Some("GLM Coding Max"),
            "planName wins over level"
        );
    }

    #[test]
    fn percentage_falls_back_to_counters() {
        let body = r#"{"code":200,"success":true,"data":{"limits":[
            {"type":"TOKENS_LIMIT","unit":3,"number":5,"usage":1000,"currentValue":250,"remaining":750},
            {"type":"CREDIT_LIMIT","unit":6,"number":1,"usage":800,"remaining":200}
        ]}}"#;
        let parsed = parse_quota(Provider::Zai, body, now()).unwrap();
        assert_eq!(parsed.windows[0].used_percent, 25.0, "currentValue / usage");
        assert_eq!(
            parsed.windows[1].used_percent, 75.0,
            "(usage - remaining) / usage"
        );
        assert!(parsed.windows[1].amount.is_some());
        assert!(parsed.plan.is_none());
    }

    #[test]
    fn bogus_five_hour_reset_is_dropped_but_sane_ones_kept() {
        let sane = h(3).timestamp_millis();
        let bogus = h(30).timestamp_millis();
        let body = format!(
            r#"{{"code":200,"success":true,"data":{{"limits":[
                {{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":10,"nextResetTime":{sane}}},
                {{"type":"TOKENS_LIMIT","unit":6,"number":1,"percentage":20,"nextResetTime":"{bogus}"}}
            ]}}}}"#
        );
        let parsed = parse_quota(Provider::Zai, &body, now()).unwrap();
        assert_eq!(parsed.windows[0].resets_at, Some(h(3)));
        assert_eq!(
            parsed.windows[1].resets_at,
            Some(h(30)),
            "numeric strings parse; only the 5-hour window is guarded"
        );
        let parsed = parse_quota(
            Provider::Zai,
            &body.replace(&sane.to_string(), &bogus.to_string()),
            now(),
        )
        .unwrap();
        assert!(
            parsed.windows[0].resets_at.is_none(),
            "30h is impossible for a 5-hour window"
        );
    }

    #[test]
    fn reset_time_forms() {
        assert_eq!(parse_reset(None, "zai").unwrap(), None);
        assert_eq!(
            parse_reset(Some(&serde_json::json!(null)), "zai").unwrap(),
            None
        );
        assert_eq!(
            parse_reset(Some(&serde_json::json!(0)), "zai").unwrap(),
            None
        );
        assert_eq!(
            parse_reset(Some(&serde_json::json!("1781448954156")), "zai").unwrap(),
            Some(ms(1781448954156))
        );
        let iso = Utc.with_ymd_and_hms(2026, 11, 21, 15, 0, 0).unwrap();
        assert_eq!(
            parse_reset(Some(&serde_json::json!("2026-11-21T15:00:00Z")), "zai").unwrap(),
            Some(iso)
        );
        assert_eq!(
            parse_reset(Some(&serde_json::json!("  ")), "zai").unwrap(),
            None
        );
        assert!(parse_reset(Some(&serde_json::json!(true)), "zai").is_err());
        assert!(parse_reset(Some(&serde_json::json!("soon")), "zai").is_err());
    }

    #[test]
    fn no_plan_and_api_errors_are_reported_with_context() {
        let err = parse_quota(Provider::Zai, &fixture("zai_no_plan.json"), now()).unwrap_err();
        let msg = err.to_string();
        assert!(msg.starts_with("zai: "), "{msg}");
        let err = parse_quota(Provider::ZaiCn, &fixture("zai_no_plan.json"), now()).unwrap_err();
        assert!(err.to_string().starts_with("zai-cn: "), "{err}");
        assert!(msg.contains("no GLM Coding Plan"), "{msg}");

        let err = parse_quota(
            Provider::Zai,
            r#"{"success":false,"code":429,"msg":"too many requests"}"#,
            now(),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("429") && err.to_string().contains("too many requests"),
            "{err}"
        );

        for body in [
            "",
            "nope",
            r#"{"success":true}"#,
            r#"{"success":true,"data":{"limits":[]}}"#,
        ] {
            assert!(parse_quota(Provider::Zai, body, now()).is_err(), "{body:?}");
        }
        let err = parse_quota(
            Provider::Zai,
            r#"{"success":true,"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5}]}}"#,
            now(),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("neither percentage nor counters"),
            "{err}"
        );
    }

    #[test]
    fn unknown_limit_types_are_skipped_and_odd_ones_named() {
        let body = r#"{"code":200,"success":true,"data":{"limits":[
            {"type":"CONCURRENCY_LIMIT","unit":5,"number":1,"percentage":0},
            {"type":"TIME_LIMIT","unit":3,"number":2,"percentage":5},
            {"type":"CREDIT_LIMIT","unit":1,"number":10,"percentage":5},
            {"type":"CREDIT_LIMIT","unit":3,"number":18,"percentage":5},
            {"type":"TOKENS_LIMIT","percentage":7}
        ]}}"#;
        let parsed = parse_quota(Provider::Zai, body, now()).unwrap();
        let ids: Vec<&str> = parsed.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["window-3", "window-2", "quota", "tools-1"]);
        let labels: Vec<&str> = parsed.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["18h window", "10d window", "Quota", "2h tools"]);
        assert_eq!(parsed.windows[3].scope, Scope::Tools);
    }

    #[test]
    fn adapters_hit_the_right_host_with_a_bearer_token() {
        for (site, host, id) in [
            (Site::International, "https://api.z.ai", "zai"),
            (Site::China, "https://open.bigmodel.cn", "zai-cn"),
        ] {
            let http = Arc::new(MockHttp::ok(&fixture("zai_quota_intl.json")));
            let adapter = Zai::with_http(
                site,
                "sk-test-key",
                &format!("{host}/"),
                Box::new(http.clone()),
            );
            assert_eq!(adapter.id(), id);
            adapter.usage().unwrap();
            let seen = http.seen();
            assert_eq!(
                seen[0].url,
                format!("{host}/api/monitor/usage/quota/limit"),
                "trailing slash trimmed"
            );
            assert!(seen[0]
                .headers
                .contains(&("Authorization", "Bearer sk-test-key".to_string())));
            assert_eq!(adapter.plan().as_deref(), Some("Pro"));
            assert!(
                !seen[0].url.contains("sk-test-key"),
                "the key never travels in the URL"
            );
        }
    }

    #[test]
    fn error_statuses_use_the_envelope_when_it_explains_the_failure() {
        // The real no-plan answer on an error status: the hint survives.
        let http = MockHttp::with(403, &fixture("zai_no_plan.json"));
        let adapter = Zai::with_http(Site::China, "k", CHINA_BASE_URL, Box::new(http));
        let err = adapter.usage().unwrap_err();
        assert!(matches!(err, Error::Protocol { .. }), "{err}");
        assert!(
            err.to_string().starts_with("zai-cn: ")
                && err.to_string().contains("no GLM Coding Plan"),
            "{err}"
        );

        // A 500 with a non-JSON body: the status error, with the body snippet.
        let http = MockHttp::with(500, "<html>upstream</html>");
        let adapter = Zai::with_http(
            Site::International,
            "k",
            INTERNATIONAL_BASE_URL,
            Box::new(http),
        );
        let err = adapter.usage().unwrap_err();
        match err {
            Error::Http { status, body, .. } => {
                assert_eq!((status, body.as_str()), (500, "<html>upstream</html>"))
            }
            other => panic!("{other:?}"),
        }

        // 401 with an envelope saying the key is bad: the env-var hint wins over "code 401".
        let http = MockHttp::with(401, r#"{"success":false,"code":401,"msg":"invalid key"}"#);
        let adapter = Zai::with_http(
            Site::International,
            "k",
            INTERNATIONAL_BASE_URL,
            Box::new(http),
        );
        let err = adapter.usage().unwrap_err();
        assert!(
            matches!(err, Error::Unauthorized { status: 401, .. }),
            "{err}"
        );
        assert!(err.to_string().contains("ZAI_API_KEY"), "{err}");

        // 429 with an envelope: the envelope message (more precise than the status).
        let http = MockHttp::with(
            429,
            r#"{"success":false,"code":429,"msg":"too many requests"}"#,
        );
        let adapter = Zai::with_http(
            Site::International,
            "k",
            INTERNATIONAL_BASE_URL,
            Box::new(http),
        );
        let err = adapter.usage().unwrap_err();
        assert!(err.to_string().contains("too many requests"), "{err}");

        // 200 with garbage: a protocol error, never a success.
        let http = MockHttp::ok("not json");
        let adapter = Zai::with_http(
            Site::International,
            "k",
            INTERNATIONAL_BASE_URL,
            Box::new(http),
        );
        assert!(adapter
            .usage()
            .unwrap_err()
            .to_string()
            .contains("cannot parse quota JSON"));
        assert!(adapter.plan().is_none());
    }

    #[test]
    fn seconds_and_millisecond_stamps_both_parse() {
        let secs = "1781448954".to_string();
        let millis = "1781448954156".to_string();
        assert_eq!(
            parse_reset(Some(&serde_json::json!(secs)), "zai").unwrap(),
            Some(ts(1781448954))
        );
        assert_eq!(
            parse_reset(Some(&serde_json::json!(millis)), "zai").unwrap(),
            Some(ms(1781448954156))
        );
        assert_eq!(
            parse_reset(Some(&serde_json::json!(1781448954i64)), "zai").unwrap(),
            Some(ts(1781448954))
        );
    }

    #[test]
    fn the_same_pool_in_two_encodings_is_one_window_preferring_counters() {
        let body = r#"{"code":200,"success":true,"data":{"limits":[
            {"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":22,"nextResetTime":1781448954156},
            {"type":"CREDIT_LIMIT","unit":5,"number":300,"usage":2000,"currentValue":440,"remaining":1560,"percentage":22,"nextResetTime":1781448954156}
        ]}}"#;
        let parsed = parse_quota(Provider::Zai, body, now()).unwrap();
        assert_eq!(parsed.windows.len(), 1, "one 5-hour window");
        assert_eq!(parsed.windows[0].id, "five-hour");
        assert_eq!(
            parsed.windows[0].amount.as_ref().unwrap().used,
            440.0,
            "the copy with counters wins"
        );
        assert_eq!(parsed.windows[0].used_percent, 22.0);
    }
}
