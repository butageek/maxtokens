// OpenCode Go — `GET https://opencode.ai/inference/go/v1/usage`.
//
// One meter per limit: `rolling` is the 5-hour limit, `weekly` and `monthly`
// the calendar windows. All three draw from the same plan allowance, so every
// window is `Scope::Shared`. Percent is how much is used; `status` flips to
// `rate-limited` once a limit is exhausted.
//
// Shape (documented on https://opencode.ai/docs/console/go#usage):
// { "usage": { "rolling":   { "status": "ok", "percent": 30,  "resetsAt": "2026-11-21T15:00:00.000Z" },
//                 "weekly":   { "status": "rate-limited", "percent": 100, "resetsAt": "…" },
//                 "monthly":  { "status": "ok", "percent": 50,  "resetsAt": "…" } } }
//
// Error responses (401/403) carry a JSON body we do not rely on.

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::http::{get_json, Http, Request};
use crate::model::{Provider, QuotaWindow, Scope, WindowStatus};

pub const DEFAULT_BASE_URL: &str = "https://opencode.ai";
const USAGE_PATH: &str = "/inference/go/v1/usage";

/// The three meters in display order.
const METERS: [(&str, &str); 3] = [
    ("rolling", "5-hour"),
    ("weekly", "Weekly"),
    ("monthly", "Monthly"),
];

pub struct OpenCodeGo {
    key: String,
    base_url: String,
    http: Box<dyn Http>,
}

impl OpenCodeGo {
    /// Production adapter: real transport, official base URL.
    pub fn new(key: impl Into<String>) -> OpenCodeGo {
        OpenCodeGo::with_http(
            key,
            DEFAULT_BASE_URL,
            Box::new(crate::http::UreqHttp::default()),
        )
    }

    /// Adapter over an injected transport and base URL (tests, proxies).
    pub fn with_http(key: impl Into<String>, base_url: &str, http: Box<dyn Http>) -> OpenCodeGo {
        OpenCodeGo {
            key: key.into(),
            base_url: base_url.trim_end_matches('/').to_string(),
            http,
        }
    }

    fn request(&self) -> Request {
        Request::get(format!("{}{USAGE_PATH}", self.base_url))
            .bearer(&self.key)
            .header("Accept", "application/json")
    }
}

impl crate::provider::Provider for OpenCodeGo {
    fn id(&self) -> &str {
        Provider::OpenCodeGo.id()
    }

    fn usage(&self) -> Result<Vec<QuotaWindow>> {
        let response = get_json(self.http.as_ref(), Provider::OpenCodeGo, &self.request())?;
        parse_usage(&response.body)
    }
}

#[derive(Deserialize)]
struct UsageResponse {
    usage: Meters,
}

#[derive(Deserialize, Default)]
struct Meters {
    #[serde(default)]
    rolling: Option<Meter>,
    #[serde(default)]
    weekly: Option<Meter>,
    #[serde(default)]
    monthly: Option<Meter>,
}

#[derive(Deserialize)]
struct Meter {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    percent: Option<f64>,
    #[serde(default, rename = "resetsAt")]
    resets_at: Option<String>,
}

/// Maps the documented JSON onto three windows. Meters the API omits are
/// omitted; a meter without a percent is an error (we would otherwise show a
/// misleading 0%).
pub fn parse_usage(body: &str) -> Result<Vec<QuotaWindow>> {
    let parsed: UsageResponse = serde_json::from_str(body).map_err(|e| {
        Error::protocol(
            Provider::OpenCodeGo.id(),
            format!("cannot parse usage JSON: {e}"),
        )
    })?;
    let meters = [
        ("rolling", parsed.usage.rolling),
        ("weekly", parsed.usage.weekly),
        ("monthly", parsed.usage.monthly),
    ];
    let mut windows = Vec::new();
    for (id, meter) in meters {
        let Some(meter) = meter else { continue };
        let label = METERS.iter().find(|m| m.0 == id).map(|m| m.1).unwrap_or(id);
        let used = meter.percent.ok_or_else(|| {
            Error::protocol(
                Provider::OpenCodeGo.id(),
                format!("meter `{id}` has no percent"),
            )
        })?;
        let resets_at = parse_resets_at(&meter.resets_at)?;
        windows.push(
            QuotaWindow::new(id, label, used, Scope::Shared)
                .status(parse_status(meter.status.as_deref()))
                .resets_at(resets_at),
        );
    }
    if windows.is_empty() {
        return Err(Error::protocol(
            Provider::OpenCodeGo.id(),
            "response has no usage meters",
        ));
    }
    Ok(windows)
}

fn parse_status(status: Option<&str>) -> WindowStatus {
    match status {
        Some("ok") => WindowStatus::Ok,
        Some("rate-limited") => WindowStatus::RateLimited,
        _ => WindowStatus::Unknown,
    }
}

fn parse_resets_at(raw: &Option<String>) -> Result<Option<chrono::DateTime<chrono::Utc>>> {
    match raw.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) => chrono::DateTime::parse_from_rfc3339(s)
            .map(|dt| Some(dt.with_timezone(&chrono::Utc)))
            .map_err(|e| {
                Error::protocol(
                    Provider::OpenCodeGo.id(),
                    format!("bad `resetsAt` `{s}`: {e}"),
                )
            }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::testing::MockHttp;
    use crate::model::WindowStatus;
    use crate::provider::Provider as _;
    use chrono::{TimeZone, Utc};
    use std::sync::Arc;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn documented_example_maps_to_three_windows() {
        let windows = parse_usage(&fixture("opencode_go_usage.json")).unwrap();
        let ids: Vec<&str> = windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["rolling", "weekly", "monthly"]);
        let labels: Vec<&str> = windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["5-hour", "Weekly", "Monthly"]);

        let rolling = &windows[0];
        assert_eq!(
            (rolling.used_percent, rolling.remaining_percent),
            (30.0, 70.0)
        );
        assert_eq!(rolling.status, WindowStatus::Ok);
        assert_eq!(rolling.scope, Scope::Shared);
        assert_eq!(
            rolling.resets_at,
            Some(Utc.with_ymd_and_hms(2026, 11, 21, 15, 0, 0).unwrap())
        );

        let weekly = &windows[1];
        assert_eq!(weekly.status, WindowStatus::RateLimited);
        assert!(weekly.is_limited());
        assert_eq!(weekly.remaining_percent, 0.0);

        assert_eq!(windows[2].used_percent, 50.0);
    }

    #[test]
    fn missing_meters_are_skipped_but_not_empty_responses() {
        let windows = parse_usage(&fixture("opencode_go_usage_rolling_only.json")).unwrap();
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].id, "rolling");

        let err = parse_usage(&fixture("opencode_go_usage_empty.json")).unwrap_err();
        assert!(err.to_string().contains("no usage meters"), "{err}");
    }

    #[test]
    fn tolerance_for_unknown_status_and_percent_bounds() {
        let body = r#"{"usage":{"rolling":{"status":"weird","percent":140,"resetsAt":null},
                                   "monthly":{"percent":-3}}}"#;
        let windows = parse_usage(body).unwrap();
        assert_eq!(windows[0].status, WindowStatus::Unknown);
        assert_eq!(windows[0].used_percent, 100.0);
        assert!(windows[0].resets_at.is_none());
        assert_eq!(
            windows[1].status,
            WindowStatus::Unknown,
            "absent status is unknown"
        );
        assert_eq!(windows[1].used_percent, 0.0);
    }

    #[test]
    fn malformed_bodies_are_protocol_errors() {
        for body in [
            "",
            "not json",
            r#"{"usage":{"rolling":{"status":"ok"}}}"#,
            r#"{"usage":null}"#,
        ] {
            assert!(parse_usage(body).is_err(), "{body:?} should fail");
        }
        let err = parse_usage(r#"{"usage":{"rolling":{"percent":1,"resetsAt":"tomorrow"}}}"#)
            .unwrap_err();
        assert!(err.to_string().contains("resetsAt"), "{err}");
    }

    #[test]
    fn adapter_sends_bearer_token_to_the_documented_url() {
        let http = Arc::new(MockHttp::ok(&fixture("opencode_go_usage.json")));
        let adapter = OpenCodeGo::with_http(
            "sk-test-key",
            "https://opencode.example/",
            Box::new(http.clone()),
        );
        assert_eq!(adapter.id(), "opencode-go");
        assert_eq!(adapter.usage().unwrap().len(), 3);
        let seen = http.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            seen[0].url, "https://opencode.example/inference/go/v1/usage",
            "trailing slash trimmed"
        );
        assert!(seen[0]
            .headers
            .contains(&("Authorization", "Bearer sk-test-key".to_string())));
        assert!(
            !seen[0].url.contains("sk-test-key"),
            "the key never travels in the URL"
        );
    }

    #[test]
    fn unauthorized_and_error_statuses_carry_the_fix() {
        let http = MockHttp::with(403, r#"{"error":"forbidden"}"#);
        let adapter = OpenCodeGo::with_http("k", "https://opencode.example", Box::new(http));
        let err = adapter.usage().unwrap_err();
        assert!(
            matches!(err, Error::Unauthorized { status: 403, .. }),
            "{err}"
        );
        assert!(err.to_string().contains("OPENCODE_GO_API_KEY"), "{err}");

        let http = MockHttp::with(500, "boom");
        let adapter = OpenCodeGo::with_http("k", "https://opencode.example", Box::new(http));
        let err = adapter.usage().unwrap_err();
        assert!(matches!(err, Error::Http { status: 500, .. }), "{err}");
    }
}
