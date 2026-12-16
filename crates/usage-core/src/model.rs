//! The normalized data model every adapter maps its provider's answer onto.
//!
//! These types are also the wire format: `maxtokens-cli --json` prints a
//! `Vec<Usage>` and the tray app hands the same JSON to the UI, so the serde
//! field names are a contract (snake_case, RFC 3339 timestamps).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

/// How a provider's credential reaches MaxTokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    /// A static API key (environment variable, then the OS credential store).
    ApiKey,
    /// A local CLI login read read-only from disk (OpenAI Codex via
    /// `~/.codex/auth.json`); never a pasted key, never refreshed by us.
    LocalCli,
}

/// The providers MaxTokens knows about.
///
/// The string ids are stable: they name the key environment variables
/// ([`crate::keys`]) and are the `provider` field of [`Usage`] JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Provider {
    /// OpenCode Go — `https://opencode.ai/inference/go/v1/usage`.
    #[serde(rename = "opencode-go")]
    OpenCodeGo,
    /// z.ai GLM Coding Plan, international site (`api.z.ai`).
    #[serde(rename = "zai")]
    Zai,
    /// OpenAI Codex (ChatGPT subscription) — the Codex CLI's local login,
    /// read read-only from `~/.codex/auth.json`.
    #[serde(rename = "codex")]
    Codex,
    /// Google Antigravity (Antigravity app / `agy` CLI login), read read-only
    /// from the OS credential store or `~/.gemini` token files.
    #[serde(rename = "antigravity")]
    Antigravity,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::OpenCodeGo,
        Provider::Zai,
        Provider::Codex,
        Provider::Antigravity,
    ];

    /// Stable identifier: the env-var suffix and the JSON `provider` field.
    pub fn id(&self) -> &'static str {
        match self {
            Provider::OpenCodeGo => "opencode-go",
            Provider::Zai => "zai",
            Provider::Codex => "codex",
            Provider::Antigravity => "antigravity",
        }
    }

    /// Human name shown in the tray, the table and the UI.
    pub fn display_name(&self) -> &'static str {
        match self {
            Provider::OpenCodeGo => "OpenCode Go",
            Provider::Zai => "z.ai GLM Coding Plan",
            Provider::Codex => "OpenAI Codex",
            Provider::Antigravity => "Google Antigravity",
        }
    }

    /// How this provider's credential is obtained: a pasted/env API key, or
    /// a local CLI login read read-only from disk (Codex).
    pub fn auth_kind(&self) -> AuthKind {
        match self {
            Provider::Codex | Provider::Antigravity => AuthKind::LocalCli,
            Provider::OpenCodeGo | Provider::Zai => AuthKind::ApiKey,
        }
    }

    pub fn from_id(id: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Poll interval used when the config does not override it.
    pub fn default_interval(&self) -> Duration {
        Duration::from_secs(DEFAULT_INTERVAL_SECS)
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl FromStr for Provider {
    type Err = UnknownProvider;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Provider::from_id(s.trim()).ok_or_else(|| UnknownProvider(s.to_string()))
    }
}

/// Error for a provider id MaxTokens does not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownProvider(pub String);

impl fmt::Display for UnknownProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known: Vec<&str> = Provider::ALL.iter().map(|p| p.id()).collect();
        write!(
            f,
            "unknown provider `{}` (known: {})",
            self.0,
            known.join(", ")
        )
    }
}

impl std::error::Error for UnknownProvider {}

/// Default poll interval when neither the config nor a flag says otherwise.
pub const DEFAULT_INTERVAL_SECS: u64 = 300;

/// Smallest interval accepted anywhere (a provider's quota moves slowly; do not
/// hammer it).
pub const MIN_INTERVAL_SECS: u64 = 10;

/// What a quota window's allowance is shared across.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// One pool shared by every model in the plan (the 5-hour / weekly / monthly meters).
    Shared,
    /// Tool calls only (z.ai's monthly MCP / web-search allowance).
    Tools,
}

/// Whether the provider says the window is exhausted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowStatus {
    #[default]
    Ok,
    RateLimited,
    /// The provider sent a status we do not know; treat as not limited.
    Unknown,
}

/// Absolute consumption when the provider reports counters (not just a percent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Amount {
    pub used: f64,
    pub total: f64,
    /// `"tokens"`, `"credits"`, `"calls"`…
    pub unit: String,
}

/// One quota window (a 5-hour rolling limit, the weekly cap, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaWindow {
    /// Stable id within a provider (`"five-hour"`, `"weekly"`, `"monthly"`, `"mcp"`, …).
    pub id: String,
    /// Short human label (`"5-hour"`, `"Weekly"`, `"MCP monthly"`).
    pub label: String,
    /// Percent of the allowance consumed, 0–100.
    pub used_percent: f64,
    /// Percent of the allowance left, 0–100.
    pub remaining_percent: f64,
    /// When the window resets; `None` when the provider does not say.
    #[serde(default)]
    pub resets_at: Option<DateTime<Utc>>,
    pub scope: Scope,
    #[serde(default)]
    pub status: WindowStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Amount>,
}

impl QuotaWindow {
    pub fn new(id: &str, label: &str, used_percent: f64, scope: Scope) -> QuotaWindow {
        let used_percent = clamp_percent(used_percent);
        QuotaWindow {
            id: id.to_string(),
            label: label.to_string(),
            used_percent,
            remaining_percent: 100.0 - used_percent,
            resets_at: None,
            scope,
            status: WindowStatus::Ok,
            amount: None,
        }
    }

    pub fn resets_at(mut self, at: Option<DateTime<Utc>>) -> QuotaWindow {
        self.resets_at = at;
        self
    }

    pub fn status(mut self, status: WindowStatus) -> QuotaWindow {
        self.status = status;
        self
    }

    pub fn amount(mut self, used: f64, total: f64, unit: &str) -> QuotaWindow {
        self.amount = Some(Amount {
            used,
            total,
            unit: unit.to_string(),
        });
        self
    }

    pub fn is_limited(&self) -> bool {
        self.status == WindowStatus::RateLimited || self.remaining_percent <= 0.0
    }
}

/// The latest reading of one provider: the normalized windows plus when they
/// were fetched, and the error of the most recent attempt if it failed.
///
/// On a failed refresh the previous windows and `fetched_at` are kept (the
/// "cached last reading") so the UI can show stale data with a marker instead
/// of blanking out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub provider: Provider,
    /// Display name, denormalized so consumers need no lookup table.
    pub name: String,
    /// Plan tier when the provider reports one (`"pro"`, `"GLM Coding Max"`, …).
    #[serde(default)]
    pub plan: Option<String>,
    /// Seconds between two fetches — the UI marks the reading stale past 2× this.
    pub interval_secs: u64,
    /// When `windows` were last fetched successfully; `None` until the first success.
    #[serde(default)]
    pub fetched_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub windows: Vec<QuotaWindow>,
    /// Error of the most recent fetch attempt, if it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Usage {
    /// An empty reading for a provider that has not been fetched yet.
    pub fn empty(provider: Provider, interval: Duration) -> Usage {
        Usage {
            provider,
            name: provider.display_name().to_string(),
            plan: None,
            interval_secs: interval.as_secs(),
            fetched_at: None,
            windows: Vec::new(),
            error: None,
        }
    }

    pub fn provider_id(&self) -> &'static str {
        self.provider.id()
    }

    /// Age of the last successful reading, if there was one.
    pub fn age(&self, now: DateTime<Utc>) -> Option<chrono::Duration> {
        self.fetched_at.map(|f| now - f)
    }

    /// A reading is stale once it is older than twice its interval.
    pub fn is_stale(&self, now: DateTime<Utc>) -> bool {
        match self.age(now) {
            None => false,
            Some(age) => age.num_seconds() >= 2 * self.interval_secs as i64,
        }
    }

    /// The most urgent window: limited first, then the one closest to its limit.
    pub fn tightest_window(&self) -> Option<&QuotaWindow> {
        self.windows
            .iter()
            .min_by(|a, b| a.remaining_percent.total_cmp(&b.remaining_percent))
    }
}

pub fn clamp_percent(p: f64) -> f64 {
    if p.is_nan() {
        0.0
    } else {
        p.clamp(0.0, 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(used: f64) -> QuotaWindow {
        QuotaWindow::new("five-hour", "5-hour", used, Scope::Shared)
    }

    #[test]
    fn provider_ids_round_trip() {
        for p in Provider::ALL {
            assert_eq!(Provider::from_id(p.id()), Some(p));
            assert_eq!(p.to_string(), p.id());
            assert_eq!(p.id().parse::<Provider>().unwrap(), p);
            assert_eq!(
                p.default_interval(),
                Duration::from_secs(DEFAULT_INTERVAL_SECS)
            );
        }
        assert_eq!(" zai\n".parse::<Provider>().unwrap(), Provider::Zai);
        let err = "nope".parse::<Provider>().unwrap_err();
        assert_eq!(err.0, "nope");
        assert!(
            err.to_string()
                .contains("opencode-go, zai, codex, antigravity"),
            "{err}"
        );
        assert_eq!(Provider::Codex.auth_kind(), AuthKind::LocalCli);
        assert_eq!(Provider::Antigravity.auth_kind(), AuthKind::LocalCli);
        assert_eq!(Provider::Zai.auth_kind(), AuthKind::ApiKey);
        assert_eq!(Provider::OpenCodeGo.auth_kind(), AuthKind::ApiKey);
        // Retired ids deserialize to an error, never to a different provider.
        assert!("zai-cn".parse::<Provider>().is_err());
    }

    #[test]
    fn provider_ids_serialize_as_kebab_case() {
        let json = serde_json::to_string(&Provider::OpenCodeGo).unwrap();
        assert_eq!(json, "\"opencode-go\"");
        let back: Provider = serde_json::from_str("\"zai\"").unwrap();
        assert_eq!(back, Provider::Zai);
    }

    #[test]
    fn window_percentages_are_clamped_and_complementary() {
        let w = window(120.0);
        assert_eq!(w.used_percent, 100.0);
        assert_eq!(w.remaining_percent, 0.0);
        assert!(w.is_limited());
        let w = window(-5.0);
        assert_eq!((w.used_percent, w.remaining_percent), (0.0, 100.0));
        let w = window(f64::NAN);
        assert_eq!(w.used_percent, 0.0);
    }

    #[test]
    fn usage_json_has_the_documented_field_names() {
        let u = Usage::empty(Provider::Zai, Duration::from_secs(60));
        let v = serde_json::to_value(&u).unwrap();
        let obj = v.as_object().unwrap();
        let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec![
                "fetched_at",
                "interval_secs",
                "name",
                "plan",
                "provider",
                "windows"
            ]
        );
        assert_eq!(v["provider"], "zai");
        assert!(v.get("error").is_none(), "error is skipped when absent");

        // Older producers may omit the newer optional fields; consumers must cope.
        let back: Usage = serde_json::from_str(
            r#"{"provider":"zai","name":"z.ai","interval_secs":60,"windows":[]}"#,
        )
        .unwrap();
        assert_eq!(back.plan, None);
        assert_eq!(back.error, None);
    }

    #[test]
    fn window_json_field_names() {
        let w = window(25.0)
            .resets_at(Some("2026-11-21T15:00:00Z".parse().unwrap()))
            .status(WindowStatus::RateLimited)
            .amount(25.0, 100.0, "tokens");
        let v = serde_json::to_value(&w).unwrap();
        assert_eq!(v["id"], "five-hour");
        assert_eq!(v["label"], "5-hour");
        assert_eq!(v["used_percent"], 25.0);
        assert_eq!(v["remaining_percent"], 75.0);
        assert_eq!(v["resets_at"], "2026-11-21T15:00:00Z", "RFC 3339, UTC");
        assert_eq!(v["scope"], "shared");
        assert_eq!(v["status"], "rate_limited");
        assert_eq!(v["amount"]["unit"], "tokens");
        let back: QuotaWindow = serde_json::from_value(v).unwrap();
        assert_eq!(back, w);
    }

    #[test]
    fn stale_means_older_than_twice_the_interval() {
        let now = Utc::now();
        let mut u = Usage::empty(Provider::Zai, Duration::from_secs(60));
        assert!(!u.is_stale(now), "never fetched is not stale, it is empty");
        u.fetched_at = Some(now - chrono::Duration::seconds(119));
        assert!(!u.is_stale(now));
        u.fetched_at = Some(now - chrono::Duration::seconds(120));
        assert!(u.is_stale(now));
    }

    #[test]
    fn tightest_window_is_the_least_remaining() {
        let mut u = Usage::empty(Provider::OpenCodeGo, Duration::from_secs(60));
        u.windows = vec![window(10.0), window(80.0), window(50.0)];
        assert_eq!(u.tightest_window().unwrap().used_percent, 80.0);
    }
}
