// OpenAI Codex (ChatGPT subscription) —
// `GET {base}/wham/usage` (or `{base}/api/codex/usage` off the ChatGPT host).
//
// Auth is the Codex CLI's local OAuth login: `<codex_home>/auth.json`, read
// read-only on EVERY poll. MaxTokens never redeems the refresh token, never
// calls the OAuth token endpoint and never writes auth.json — the Codex CLI
// owns refresh-token rotation, and refreshing externally would invalidate
// its session. Re-reading per poll means a refresh by the CLI is picked up
// on the next poll without restarting MaxTokens.
//
// Shape (hand-written, synthetic):
// { "plan_type": "plus",
//   "rate_limit": { "allowed": true, "limit_reached": false,
//     "primary_window":   { "used_percent": 15, "limit_window_seconds": 18000,
//                           "reset_after_seconds": 14250, "reset_at": 1781448954 },
//     "secondary_window": { "used_percent": 45, "limit_window_seconds": 604800,
//                           "reset_after_seconds": 320100, "reset_at": 1781967354 } },
//   "additional_rate_limits": [ { "limit_name": "Codex Spark",
//     "metered_feature": "codex_spark", "rate_limit": { … } } ],
//   "code_review_rate_limit": { … },
//   "credits": { "has_credits": false, "unlimited": false, "balance": null } }
//
// Window-role normalization (which window is the 5-hour session vs the
// weekly cap) follows the approach of CodexBar / TokenBar's MIT-licensed
// window role normalizer; re-implemented here, not copied.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::http::{get_json, Http, Request};
use crate::model::{clamp_percent, Provider, QuotaWindow, Scope, WindowStatus};

pub const DEFAULT_BASE_URL: &str = "https://chatgpt.com/backend-api";

const FIVE_HOUR_MIN: i64 = 300;
const WEEK_MIN: i64 = 10_080;
const HOUR_MIN: i64 = 60;
const DAY_MIN: i64 = 1_440;

const EXPIRED_MESSAGE: &str = "codex: access token expired — run a `codex` command or \
     `codex login` to refresh your ChatGPT login.";
const API_KEY_MESSAGE: &str = "codex: Codex CLI is signed in with an API key, which has no \
     ChatGPT subscription quota — run `codex login` with a ChatGPT account.";

/// The Codex adapter. Holds only the Codex home directory and the transport:
/// the access token is re-read from `auth.json` on every `usage()` call, so
/// it is never cached across polls (and never logged).
pub struct Codex {
    codex_home: PathBuf,
    base_url: Option<String>,
    http: Box<dyn Http>,
    plan: Mutex<Option<String>>,
}

impl Codex {
    /// Production adapter: real transport, home resolved from the environment.
    pub fn new(codex_home: impl Into<PathBuf>) -> Codex {
        Codex::with_http(codex_home, None, Box::new(crate::http::UreqHttp::default()))
    }

    /// Adapter over an injected transport and an optional explicit base URL
    /// override (tests, proxies; `None` = `CODEX_API_BASE`, then the
    /// `chatgpt_base_url` in `<codex_home>/config.toml`, then the default).
    pub fn with_http(
        codex_home: impl Into<PathBuf>,
        base_url: Option<&str>,
        http: Box<dyn Http>,
    ) -> Codex {
        Codex {
            codex_home: codex_home.into(),
            base_url: base_url.map(str::to_string),
            http,
            plan: Mutex::new(None),
        }
    }

    pub fn codex_home(&self) -> &Path {
        &self.codex_home
    }

    /// The raw base URL before normalization: explicit override, then
    /// `CODEX_API_BASE`, then `config.toml`, then the default.
    fn resolve_base_url_raw(&self) -> String {
        if let Some(explicit) = self
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return explicit.to_string();
        }
        if let Ok(env) = std::env::var("CODEX_API_BASE") {
            let env = env.trim();
            if !env.is_empty() {
                return env.to_string();
            }
        }
        if let Some(from_config) = read_config_base_url(&self.codex_home) {
            return from_config;
        }
        DEFAULT_BASE_URL.to_string()
    }

    fn usage_url(&self) -> String {
        usage_url(&normalize_base_url(&self.resolve_base_url_raw()))
    }
}

impl crate::provider::Provider for Codex {
    fn id(&self) -> &str {
        Provider::Codex.id()
    }

    fn usage(&self) -> Result<Vec<QuotaWindow>> {
        let session = read_session(&self.codex_home, Utc::now().timestamp())?;
        let mut request = Request::get(self.usage_url())
            .bearer(&session.access_token)
            .header("Accept", "application/json");
        if let Some(account_id) = &session.account_id {
            request = request.header("ChatGPT-Account-Id", account_id.clone());
        }
        let response = get_json(self.http.as_ref(), Provider::Codex, &request)?;
        let parsed = parse_usage(
            &response.body,
            Utc::now(),
            session.plan_from_token.as_deref(),
        )?;
        *self.plan.lock().unwrap_or_else(|e| e.into_inner()) = parsed.plan;
        Ok(parsed.windows)
    }

    fn plan(&self) -> Option<String> {
        self.plan.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Where the Codex CLI keeps `auth.json`: `$CODEX_HOME` when set, else
/// `~/.codex` (the profile directory is `USERPROFILE` on Windows, `HOME`
/// elsewhere, with the other as fallback).
pub fn resolve_home() -> Option<PathBuf> {
    let env_home = std::env::var("CODEX_HOME").ok();
    resolve_home_from(env_home.as_deref(), env_dir("HOME"), env_dir("USERPROFILE"))
}

fn env_dir(var: &str) -> Option<PathBuf> {
    let raw = std::env::var_os(var)?;
    if raw.is_empty() {
        None
    } else {
        Some(PathBuf::from(raw))
    }
}

/// [`resolve_home`] over explicit inputs (tests; no environment access).
fn resolve_home_from(
    codex_home_env: Option<&str>,
    home: Option<PathBuf>,
    userprofile: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(env) = codex_home_env.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(env));
    }
    let primary = if cfg!(target_os = "windows") {
        userprofile.or(home)
    } else {
        home.or(userprofile)
    };
    primary.map(|dir| dir.join(".codex"))
}

/// The effective Codex home for a manual override from the app's settings:
/// accepts either the home directory or the `auth.json` path itself; falls
/// back to [`resolve_home`] when `override_path` is `None`.
pub fn resolve_home_with_override(override_path: Option<&Path>) -> Option<PathBuf> {
    override_path
        .map(normalize_manual_home)
        .or_else(resolve_home)
}

fn normalize_manual_home(path: &Path) -> PathBuf {
    let is_auth_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("auth.json"));
    if is_auth_file {
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf())
    } else {
        path.to_path_buf()
    }
}

/// Whether `<home>/auth.json` exists (any contents — even an API-key-only or
/// malformed file counts, so `--provider codex` can surface the exact
/// diagnostic instead of a bare "not configured").
pub fn has_auth_file(home: &Path) -> bool {
    home.join("auth.json").is_file()
}

/// Whether `<home>/auth.json` holds a usable ChatGPT login (a non-empty
/// access token). Expiry is not checked here: an expired token still counts
/// as signed in, and `usage()` reports the precise "run `codex login`" error.
pub fn has_local_login(home: &Path) -> bool {
    let Ok(contents) = std::fs::read_to_string(home.join("auth.json")) else {
        return false;
    };
    let Ok(auth) = serde_json::from_str::<AuthFile>(&contents) else {
        return false;
    };
    trimmed_non_empty(
        auth.tokens
            .as_ref()
            .and_then(|tokens| tokens.access_token.as_deref()),
    )
    .is_some()
}

/// Trims and drops empties: the one shape every credential field takes.
fn trimmed_non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

// --- auth.json ---------------------------------------------------------------
//
// Deliberately no `Debug` on anything in this section: the values are
// credentials, and a printed value must never show one. The `refresh_token`
// field is not even modeled — an unknown field is ignored by serde, and what
// is never read can never leak into a log or an error.

#[derive(Deserialize)]
struct AuthFile {
    /// `OPENAI_API_KEY`: set (instead of `tokens`) when the CLI is signed in
    /// with a bare API key — which carries no ChatGPT subscription quota.
    #[serde(default, rename = "OPENAI_API_KEY", alias = "openaiApiKey")]
    openai_api_key: Option<String>,
    #[serde(default)]
    tokens: Option<Tokens>,
}

#[derive(Deserialize)]
struct Tokens {
    #[serde(default, alias = "idToken")]
    id_token: Option<String>,
    #[serde(default, alias = "accessToken")]
    access_token: Option<String>,
    #[serde(default, alias = "accountId")]
    account_id: Option<String>,
}

/// The credentials one poll needs. No `Debug` (it holds the access token).
struct Session {
    access_token: String,
    account_id: Option<String>,
    plan_from_token: Option<String>,
}

/// Reads and interprets `<home>/auth.json` right now. `now` is a Unix
/// timestamp, passed in so tests can pin the expiry check.
fn read_session(home: &Path, now: i64) -> Result<Session> {
    let path = home.join("auth.json");
    let contents = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::no_key(Provider::Codex));
        }
        Err(e) => {
            return Err(Error::io(
                "reading Codex CLI credentials (auth.json)".to_string(),
                e,
            ));
        }
    };
    // serde_json errors name a line/column, never the input, so including
    // the parse error cannot echo a token into the message.
    let auth: AuthFile = serde_json::from_str(&contents).map_err(|e| {
        Error::protocol(Provider::Codex.id(), format!("cannot parse auth.json: {e}"))
    })?;

    if let Some(access_token) = trimmed_non_empty(
        auth.tokens
            .as_ref()
            .and_then(|tokens| tokens.access_token.as_deref()),
    ) {
        let id_claims = auth
            .tokens
            .as_ref()
            .and_then(|tokens| tokens.id_token.as_deref())
            .and_then(jwt_claims);
        let access_claims = jwt_claims(&access_token);
        if let Some(exp) = access_claims.as_ref().and_then(exp_from_claims) {
            if now >= exp {
                return Err(Error::Other(EXPIRED_MESSAGE.to_string()));
            }
        }
        let account_id = trimmed_non_empty(
            auth.tokens
                .as_ref()
                .and_then(|tokens| tokens.account_id.as_deref()),
        )
        .or_else(|| id_claims.as_ref().and_then(account_from_claims))
        .or_else(|| access_claims.as_ref().and_then(account_from_claims));
        let plan_from_token = id_claims
            .as_ref()
            .and_then(plan_from_claims)
            .or_else(|| access_claims.as_ref().and_then(plan_from_claims));
        return Ok(Session {
            access_token,
            account_id,
            plan_from_token,
        });
    }

    if trimmed_non_empty(auth.openai_api_key.as_deref()).is_some() {
        return Err(Error::Other(API_KEY_MESSAGE.to_string()));
    }

    Err(Error::protocol(
        Provider::Codex.id(),
        "auth.json has no access token — sign in with `codex login` using a ChatGPT account",
    ))
}

/// Decodes a JWT's payload claims (base64url, signature NOT verified — the
/// claims only pick an account id, a plan label and an expiry hint; the
/// server is the authority on the token). `None` for opaque/non-JWT tokens.
fn jwt_claims(token: &str) -> Option<serde_json::Value> {
    let token = token.trim();
    let mut parts = token.split('.');
    let _header = parts.next()?;
    let payload = parts.next()?;
    // Exactly three segments, and the payload must be a non-empty object.
    if parts.next().is_none() || parts.next().is_some() || payload.is_empty() {
        return None;
    }
    let bytes = base64url_decode(payload)?;
    serde_json::from_slice(&bytes).ok()
}

/// Small pure-Rust base64url decoder (padding optional; the standard
/// alphabet is accepted too). `None` on any non-alphabet byte or a length
/// that cannot be a whole number of bytes.
fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let input = input.trim_end_matches('=');
    if input.len() % 4 == 1 {
        return None;
    }
    fn value(byte: u8) -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a' + 26)),
            b'0'..=b'9' => Some(u32::from(byte - b'0' + 52)),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut nbits: u32 = 0;
    for &byte in input.as_bytes() {
        acc = (acc << 6) | value(byte)?;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            out.push((acc >> nbits) as u8);
            // Keep only the not-yet-emitted low bits.
            acc &= (1u32 << nbits) - 1;
        }
    }
    Some(out)
}

fn claim_string(claims: &serde_json::Value, key: &str) -> Option<String> {
    trimmed_non_empty(claims.get(key)?.as_str())
}

fn account_from_claims(claims: &serde_json::Value) -> Option<String> {
    claim_string(claims, "chatgpt_account_id")
        .or_else(|| {
            claims
                .get("https://api.openai.com/auth")
                .and_then(|auth| claim_string(auth, "chatgpt_account_id"))
        })
        .or_else(|| {
            claims
                .get("organizations")?
                .as_array()?
                .iter()
                .find_map(|org| claim_string(org, "id"))
        })
}

fn plan_from_claims(claims: &serde_json::Value) -> Option<String> {
    claims
        .get("https://api.openai.com/auth")
        .and_then(|auth| claim_string(auth, "chatgpt_plan_type"))
}

/// The `exp` claim as a signed integer Unix timestamp. Anything else
/// (float, string, out of range) is ignored — the server stays the
/// authority, and a malformed claim must not look like an expired token.
fn exp_from_claims(claims: &serde_json::Value) -> Option<i64> {
    claims.get("exp")?.as_i64()
}

// --- base URL -----------------------------------------------------------------

/// Only the root setting can route authenticated requests. Identical text
/// inside a multiline string or a nested table has no authority over the URL.
fn read_config_base_url(home: &Path) -> Option<String> {
    let contents = std::fs::read_to_string(home.join("config.toml")).ok()?;
    parse_config_base_url(&contents)
}

fn parse_config_base_url(contents: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Config {
        chatgpt_base_url: Option<String>,
    }

    let config = toml::from_str::<Config>(contents).ok()?;
    trimmed_non_empty(config.chatgpt_base_url.as_deref())
}

/// Trims whitespace and trailing slashes; an empty value falls back to the
/// default. A bare ChatGPT host gains `/backend-api` (the Codex CLI's own
/// normalization), so `https://chatgpt.com` and the default agree.
fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return DEFAULT_BASE_URL.to_string();
    }
    let host = trimmed
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next());
    let is_chatgpt = host == Some("chatgpt.com") || host == Some("chat.openai.com");
    if is_chatgpt && !trimmed.contains("/backend-api") {
        format!("{trimmed}/backend-api")
    } else {
        trimmed.to_string()
    }
}

/// The usage endpoint under a normalized base URL: `/wham/usage` on a
/// `…/backend-api` base (the ChatGPT host), `/api/codex/usage` elsewhere.
fn usage_url(base: &str) -> String {
    if base.contains("/backend-api") {
        format!("{base}/wham/usage")
    } else {
        format!("{base}/api/codex/usage")
    }
}

// --- usage response -------------------------------------------------------------

#[derive(Deserialize)]
struct RateLimitStatusPayload {
    #[serde(default)]
    plan_type: Option<String>,
    #[serde(default)]
    rate_limit: Option<RateLimit>,
    #[serde(default)]
    additional_rate_limits: Option<Vec<AdditionalRateLimit>>,
    #[serde(default)]
    code_review_rate_limit: Option<RateLimit>,
}

#[derive(Deserialize)]
struct AdditionalRateLimit {
    #[serde(default)]
    limit_name: Option<String>,
    #[serde(default)]
    metered_feature: Option<String>,
    #[serde(default)]
    rate_limit: Option<RateLimit>,
}

#[derive(Deserialize)]
struct RateLimit {
    #[serde(default)]
    allowed: Option<bool>,
    #[serde(default)]
    limit_reached: Option<bool>,
    #[serde(default)]
    primary_window: Option<Window>,
    #[serde(default)]
    secondary_window: Option<Window>,
}

#[derive(Deserialize)]
struct Window {
    #[serde(default)]
    used_percent: Option<f64>,
    #[serde(default)]
    limit_window_seconds: Option<f64>,
    #[serde(default)]
    reset_after_seconds: Option<f64>,
    #[serde(default)]
    reset_at: Option<f64>,
}

#[derive(Debug)]
pub struct Parsed {
    pub windows: Vec<QuotaWindow>,
    pub plan: Option<String>,
}

/// The body of a 2xx response as windows (what the parser tests exercise).
/// `plan_from_token` is the JWT-derived fallback plan (see [`read_session`]).
pub fn parse_usage(
    body: &str,
    now: DateTime<Utc>,
    plan_from_token: Option<&str>,
) -> Result<Parsed> {
    let payload: RateLimitStatusPayload = serde_json::from_str(body).map_err(|e| {
        Error::protocol(
            Provider::Codex.id(),
            format!("cannot parse usage JSON: {e}"),
        )
    })?;

    let mut windows = Vec::new();
    if let Some(rate_limit) = &payload.rate_limit {
        emit_group(rate_limit, now, &GroupKind::Main, &mut windows);
    }
    if let Some(additional) = &payload.additional_rate_limits {
        for entry in additional {
            let Some(rate_limit) = &entry.rate_limit else {
                continue;
            };
            let name = trimmed_non_empty(entry.limit_name.as_deref())
                .or_else(|| trimmed_non_empty(entry.metered_feature.as_deref()))
                .unwrap_or_else(|| "Extra".to_string());
            let slug = slugify(&name);
            let slug = if slug.is_empty() {
                "extra".to_string()
            } else {
                slug
            };
            emit_group(
                rate_limit,
                now,
                &GroupKind::Additional { slug, name },
                &mut windows,
            );
        }
    }
    if let Some(rate_limit) = &payload.code_review_rate_limit {
        emit_group(rate_limit, now, &GroupKind::CodeReview, &mut windows);
    }

    if windows.is_empty() {
        return Err(Error::protocol(
            Provider::Codex.id(),
            "no usable rate-limit windows in response",
        ));
    }
    let plan = format_plan(payload.plan_type.as_deref()).or_else(|| format_plan(plan_from_token));
    Ok(Parsed { windows, plan })
}

/// Which rate-limit group a window belongs to (drives id/label/scope).
enum GroupKind {
    Main,
    Additional { slug: String, name: String },
    CodeReview,
}

/// One usable window before naming/status: percent (clamped), length in
/// minutes when the server says, and the resolved reset stamp.
struct RawWindow {
    used_percent: f64,
    minutes: Option<i64>,
    resets_at: Option<DateTime<Utc>>,
}

/// The windows of one `rate_limit` group as `QuotaWindow`s, in display order
/// (5-hour first, weekly second), with the group's limit status applied: a
/// window at 100% is limited; otherwise a group the server calls limited
/// (`limit_reached`, or `allowed == false`) marks only its tightest window —
/// never a sibling sitting at 20%.
fn emit_group(
    rate_limit: &RateLimit,
    now: DateTime<Utc>,
    kind: &GroupKind,
    out: &mut Vec<QuotaWindow>,
) {
    // (is_primary_slot, window) in slot order, skipping unusable windows.
    let mut entries: Vec<(bool, RawWindow)> = Vec::new();
    for (is_primary, slot) in [
        (true, &rate_limit.primary_window),
        (false, &rate_limit.secondary_window),
    ] {
        if let Some(window) = slot.as_ref().and_then(|w| raw_window(w, now)) {
            entries.push((is_primary, window));
        }
    }
    if entries.is_empty() {
        return;
    }

    let mut roled: Vec<(Role, RawWindow)> = entries
        .into_iter()
        .map(|(is_primary, window)| {
            let fallback = if is_primary {
                Role::FiveHour
            } else {
                Role::Weekly
            };
            (role_of(window.minutes, fallback), window)
        })
        .collect();
    // Both slots present and the primary slot carries the weekly window:
    // swap so the session window is first.
    if roled.len() == 2 && roled[0].0 == Role::Weekly && roled[1].0 != Role::Weekly {
        roled.swap(0, 1);
    }

    let any_full = roled.iter().any(|(_, w)| w.used_percent >= 100.0);
    let group_limited =
        (rate_limit.limit_reached == Some(true) || rate_limit.allowed == Some(false)) && !any_full;
    let mut tightest: Option<usize> = None;
    for (index, (_, window)) in roled.iter().enumerate() {
        let is_tightest =
            tightest.is_none_or(|current| window.used_percent > roled[current].1.used_percent);
        if is_tightest {
            tightest = Some(index);
        }
    }

    for (index, (role, window)) in roled.into_iter().enumerate() {
        let (id, label) = id_label(kind, &role);
        let scope = match kind {
            GroupKind::CodeReview => Scope::Tools,
            GroupKind::Main | GroupKind::Additional { .. } => Scope::Shared,
        };
        let status = if window.used_percent >= 100.0 || (group_limited && tightest == Some(index)) {
            WindowStatus::RateLimited
        } else {
            WindowStatus::Ok
        };
        out.push(
            QuotaWindow::new(&id, &label, window.used_percent, scope)
                .resets_at(window.resets_at)
                .status(status),
        );
    }
}

fn raw_window(window: &Window, now: DateTime<Utc>) -> Option<RawWindow> {
    let used_percent = clamp_percent(window.used_percent?);
    let minutes = window
        .limit_window_seconds
        .filter(|s| *s > 0.0)
        .map(|s| (s / 60.0).round() as i64)
        .filter(|m| *m > 0);
    Some(RawWindow {
        used_percent,
        minutes,
        resets_at: resets_at(window, now),
    })
}

/// `reset_at` (epoch seconds) wins; otherwise `now + reset_after_seconds`.
fn resets_at(window: &Window, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if let Some(at) = window.reset_at.filter(|t| *t > 0.0) {
        if let Some(at) = DateTime::from_timestamp(at as i64, 0) {
            return Some(at);
        }
    }
    window
        .reset_after_seconds
        .filter(|s| *s > 0.0)
        .and_then(|s| now.checked_add_signed(chrono::Duration::seconds(s as i64)))
}

/// A window's role: the 5-hour session, the weekly cap, or a non-standard
/// length the server actually reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    FiveHour,
    Weekly,
    Generic(i64),
}

fn role_of(minutes: Option<i64>, fallback: Role) -> Role {
    match minutes {
        Some(m) if (m - WEEK_MIN).abs() <= DAY_MIN => Role::Weekly,
        Some(m) if (m - FIVE_HOUR_MIN).abs() <= HOUR_MIN => Role::FiveHour,
        Some(m) => Role::Generic(m),
        None => fallback,
    }
}

/// `"{d}-day"` when the length is whole days, `"{h}-hour"` for whole hours,
/// else `"{m}-min"`.
fn generic_label(minutes: i64) -> String {
    if minutes != 0 && minutes % DAY_MIN == 0 {
        format!("{}-day", minutes / DAY_MIN)
    } else if minutes != 0 && minutes % HOUR_MIN == 0 {
        format!("{}-hour", minutes / HOUR_MIN)
    } else {
        format!("{minutes}-min")
    }
}

fn id_label(kind: &GroupKind, role: &Role) -> (String, String) {
    match kind {
        GroupKind::Main => match role {
            Role::FiveHour => ("five-hour".into(), "5-hour".into()),
            Role::Weekly => ("weekly".into(), "Weekly".into()),
            Role::Generic(m) => {
                let label = generic_label(*m);
                (label.clone(), label)
            }
        },
        GroupKind::Additional { slug, name } => match role {
            Role::FiveHour => (slug.clone(), format!("{name} 5-hour")),
            Role::Weekly => (format!("{slug}-weekly"), format!("{name} Weekly")),
            Role::Generic(m) => {
                let label = generic_label(*m);
                (format!("{slug}-{label}"), format!("{name} {label}"))
            }
        },
        GroupKind::CodeReview => match role {
            Role::FiveHour => ("code-review".into(), "Code review".into()),
            Role::Weekly => ("code-review-weekly".into(), "Code review Weekly".into()),
            Role::Generic(m) => {
                let label = generic_label(*m);
                (
                    format!("code-review-{label}"),
                    format!("Code review {label}"),
                )
            }
        },
    }
}

/// Kebab-cases a display name into an id slug (`"Codex Spark"` →
/// `"codex-spark"`); empty when nothing alphanumeric survives.
fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_was_dash = true;
    for ch in name.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            last_was_dash = false;
        } else if !last_was_dash {
            out.push('-');
            last_was_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// The plan slug (`"prolite"`, `"edu_plus"`, …) as a display label. Unknown /
/// guest / empty plans are `None` (no label to show).
pub fn format_plan(raw: Option<&str>) -> Option<String> {
    let slug = raw?.trim().to_lowercase();
    if slug.is_empty() || slug == "unknown" || slug == "guest" {
        return None;
    }
    let known = match slug.as_str() {
        "free" => Some("Free"),
        "go" => Some("Go"),
        "plus" => Some("Plus"),
        "pro" => Some("Pro"),
        "prolite" => Some("Pro Lite"),
        "promax" => Some("Pro Max"),
        "team" => Some("Team"),
        "business" => Some("Business"),
        "enterprise" => Some("Enterprise"),
        "edu" | "education" => Some("Edu"),
        "edu_plus" => Some("Edu Plus"),
        "edu_pro" => Some("Edu Pro"),
        "free_workspace" => Some("Free Workspace"),
        _ => None,
    };
    if let Some(known) = known {
        return Some(known.to_string());
    }
    // Any other slug: title-case each `_`-separated word.
    let titled: Vec<String> = slug
        .split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    (!titled.is_empty()).then(|| titled.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::testing::MockHttp;
    use crate::provider::Provider as _;
    use chrono::TimeZone;
    use serde_json::json;
    use std::sync::{Arc, Mutex as StdMutex};

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 6, 14, 12, 0, 0).unwrap()
    }

    fn ts(v: i64) -> DateTime<Utc> {
        Utc.timestamp_opt(v, 0).unwrap()
    }

    /// A unique temp Codex home, removed on drop. Tests write synthetic
    /// `auth.json` files (fake tokens only) into it.
    struct TempHome(PathBuf);

    impl TempHome {
        fn new() -> TempHome {
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let unique = format!(
                "maxtokens-codex-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            );
            let dir = std::env::temp_dir().join(unique);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempHome(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn write_auth(&self, contents: &str) {
            std::fs::write(self.0.join("auth.json"), contents).unwrap();
        }

        fn write_config(&self, contents: &str) {
            std::fs::write(self.0.join("config.toml"), contents).unwrap();
        }
    }

    impl Drop for TempHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn base64url_encode(bytes: &[u8]) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                u32::from(chunk[0]),
                u32::from(*chunk.get(1).unwrap_or(&0)),
                u32::from(*chunk.get(2).unwrap_or(&0)),
            ];
            let n = (b[0] << 16) | (b[1] << 8) | b[2];
            out.push(ALPHABET[(n >> 18) as usize & 63] as char);
            out.push(ALPHABET[(n >> 12) as usize & 63] as char);
            if chunk.len() > 1 {
                out.push(ALPHABET[(n >> 6) as usize & 63] as char);
            }
            if chunk.len() > 2 {
                out.push(ALPHABET[n as usize & 63] as char);
            }
        }
        out
    }

    fn make_jwt(claims: serde_json::Value) -> String {
        let header = base64url_encode(br#"{"alg":"none","typ":"JWT"}"#);
        let payload = base64url_encode(claims.to_string().as_bytes());
        format!("{header}.{payload}.c2ln")
    }

    fn auth_with_token(token: &str) -> String {
        format!(r#"{{"auth_mode":"chatgpt","tokens":{{"access_token":"{token}"}}}}"#)
    }

    #[test]
    fn base64url_decode_known_vectors() {
        assert_eq!(base64url_decode("").unwrap(), Vec::<u8>::new());
        assert_eq!(base64url_decode("eyJhIjoxfQ").unwrap(), br#"{"a":1}"#);
        assert_eq!(base64url_decode("eyJhIjoxfQ==").unwrap(), br#"{"a":1}"#);
        assert_eq!(base64url_decode("YWI").unwrap(), b"ab");
        assert_eq!(base64url_decode("YQ").unwrap(), b"a");
        assert_eq!(base64url_decode("!!!"), None);
        assert_eq!(
            base64url_decode("abcde"),
            None,
            "len % 4 == 1 cannot decode"
        );
        assert_eq!(base64url_decode("a b"), None, "whitespace is not tolerated");
    }

    #[test]
    fn jwt_claims_round_trip_and_opaque_tokens() {
        let token = make_jwt(json!({"exp": 1781448954, "email": "synthetic@example.invalid"}));
        let claims = jwt_claims(&token).unwrap();
        assert_eq!(claims["exp"], 1781448954);
        assert_eq!(exp_from_claims(&claims), Some(1781448954));

        assert_eq!(jwt_claims("opaque-token"), None);
        assert_eq!(jwt_claims("only.two"), None, "two segments is not a JWT");
        assert_eq!(jwt_claims("a..c"), None, "empty payload");
        assert_eq!(jwt_claims("a.!!!.c"), None, "undecodable payload");
        assert_eq!(jwt_claims(""), None);

        // A float exp is not an integer timestamp: ignored, never "expired".
        let claims = jwt_claims(&make_jwt(json!({"exp": 1000.5}))).unwrap();
        assert_eq!(exp_from_claims(&claims), None);
    }

    #[test]
    fn account_id_priority_tokens_then_id_token_then_access_token() {
        let home = TempHome::new();
        let id_token = make_jwt(json!({
            "chatgpt_account_id": "id-token-account",
            "https://api.openai.com/auth": {"chatgpt_plan_type": "prolite"}
        }));
        let access_token = make_jwt(json!({
            "chatgpt_account_id": "access-account",
            "https://api.openai.com/auth": {"chatgpt_plan_type": "plus"},
            "exp": 4_102_444_800_i64
        }));

        // tokens.account_id wins over both JWTs.
        home.write_auth(&format!(
            r#"{{"tokens":{{"id_token":"{id_token}","access_token":"{access_token}","account_id":"tokens-account"}}}}"#
        ));
        let session = read_session(home.path(), now().timestamp()).unwrap();
        assert_eq!(session.account_id.as_deref(), Some("tokens-account"));
        assert_eq!(session.plan_from_token.as_deref(), Some("prolite"));

        // No tokens.account_id: the id_token's claims win.
        home.write_auth(&format!(
            r#"{{"tokens":{{"id_token":"{id_token}","access_token":"{access_token}"}}}}"#
        ));
        let session = read_session(home.path(), now().timestamp()).unwrap();
        assert_eq!(session.account_id.as_deref(), Some("id-token-account"));

        // Nested auth claim, then organizations, then access token claims.
        let id_token = make_jwt(json!({
            "https://api.openai.com/auth": {"chatgpt_account_id": "nested-id"},
            "organizations": [{"id": "org-id"}]
        }));
        home.write_auth(&format!(
            r#"{{"tokens":{{"id_token":"{id_token}","access_token":"{access_token}"}}}}"#
        ));
        let session = read_session(home.path(), now().timestamp()).unwrap();
        assert_eq!(session.account_id.as_deref(), Some("nested-id"));

        let id_token = make_jwt(json!({
            "organizations": [{"id": ""}, {"id": "org-id"}]
        }));
        home.write_auth(&format!(
            r#"{{"tokens":{{"id_token":"{id_token}","access_token":"{access_token}"}}}}"#
        ));
        let session = read_session(home.path(), now().timestamp()).unwrap();
        assert_eq!(session.account_id.as_deref(), Some("org-id"));

        // Opaque access token + no account anywhere: no header, still usable.
        home.write_auth(&auth_with_token("opaque-token-value"));
        let session = read_session(home.path(), now().timestamp()).unwrap();
        assert_eq!(session.access_token, "opaque-token-value");
        assert_eq!(session.account_id, None);
    }

    #[test]
    fn camel_case_auth_fields_are_accepted() {
        let home = TempHome::new();
        home.write_auth(
            r#"{"authMode":"chatgpt","tokens":{"accessToken":"tok","accountId":"acct-camel"}}"#,
        );
        let session = read_session(home.path(), now().timestamp()).unwrap();
        assert_eq!(session.access_token, "tok");
        assert_eq!(session.account_id.as_deref(), Some("acct-camel"));
    }

    #[test]
    fn a_manual_home_can_be_the_directory_or_its_auth_json() {
        let dir = Path::new("custom-codex-home");
        assert_eq!(
            resolve_home_with_override(Some(dir)),
            Some(dir.to_path_buf())
        );
        assert_eq!(
            resolve_home_with_override(Some(&dir.join("auth.json"))),
            Some(dir.to_path_buf())
        );
    }

    #[test]
    fn resolve_home_from_env_then_default_dirs() {
        let resolved = resolve_home_from(
            Some("  /x/.codex  "),
            Some(PathBuf::from("/home/u")),
            Some(PathBuf::from("/users/u")),
        );
        assert_eq!(
            resolved,
            Some(PathBuf::from("/x/.codex")),
            "CODEX_HOME wins"
        );

        let resolved = resolve_home_from(
            Some("   "),
            Some(PathBuf::from("/home/u")),
            Some(PathBuf::from("/users/u")),
        );
        if cfg!(target_os = "windows") {
            assert_eq!(resolved, Some(PathBuf::from("/users/u").join(".codex")));
        } else {
            assert_eq!(resolved, Some(PathBuf::from("/home/u").join(".codex")));
        }
        assert_eq!(resolve_home_from(None, None, None), None);
        // Fallbacks still resolve when the primary is missing.
        assert!(resolve_home_from(None, None, Some(PathBuf::from("/users/u"))).is_some());
        assert!(resolve_home_from(None, Some(PathBuf::from("/home/u")), None).is_some());
    }

    #[test]
    fn base_url_normalization_and_endpoint_paths() {
        assert_eq!(
            normalize_base_url("https://chatgpt.com"),
            "https://chatgpt.com/backend-api"
        );
        assert_eq!(
            normalize_base_url("https://chatgpt.com/"),
            "https://chatgpt.com/backend-api"
        );
        assert_eq!(
            normalize_base_url("https://chat.openai.com"),
            "https://chat.openai.com/backend-api"
        );
        assert_eq!(
            normalize_base_url("https://chatgpt.com/backend-api"),
            "https://chatgpt.com/backend-api",
            "no double append"
        );
        assert_eq!(normalize_base_url("  "), DEFAULT_BASE_URL);
        assert_eq!(
            normalize_base_url("https://proxy.example/"),
            "https://proxy.example"
        );

        assert_eq!(
            usage_url("https://chatgpt.com/backend-api"),
            "https://chatgpt.com/backend-api/wham/usage"
        );
        assert_eq!(
            usage_url(DEFAULT_BASE_URL),
            "https://chatgpt.com/backend-api/wham/usage"
        );
        assert_eq!(
            usage_url("https://proxy.example"),
            "https://proxy.example/api/codex/usage"
        );
    }

    #[test]
    fn config_toml_chatgpt_base_url() {
        assert_eq!(
            parse_config_base_url("chatgpt_base_url = \"https://proxy.example/base\"\n"),
            Some("https://proxy.example/base".into())
        );
        assert_eq!(
            parse_config_base_url("chatgpt_base_url = 'https://proxy.example'\n"),
            Some("https://proxy.example".into())
        );
        assert_eq!(
            parse_config_base_url("# chatgpt_base_url = \"https://off.example\"\nmodel = \"x\"\n"),
            None,
            "commented-out lines do not count"
        );
        assert_eq!(
            parse_config_base_url("chatgpt_base_url = \"https://x.example\" # trailing\n"),
            Some("https://x.example".into())
        );
        assert_eq!(parse_config_base_url("model = \"gpt\"\n"), None);
        assert_eq!(parse_config_base_url(""), None);
    }

    #[test]
    fn documented_example_maps_to_five_hour_and_weekly() {
        let parsed = parse_usage(&fixture("codex_usage.json"), now(), None).unwrap();
        let ids: Vec<&str> = parsed.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["five-hour", "weekly"]);
        let labels: Vec<&str> = parsed.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["5-hour", "Weekly"]);
        assert_eq!(parsed.plan.as_deref(), Some("Plus"));

        let five = &parsed.windows[0];
        assert_eq!((five.used_percent, five.remaining_percent), (15.0, 85.0));
        assert_eq!(five.scope, Scope::Shared);
        assert_eq!(five.status, WindowStatus::Ok);
        assert_eq!(five.resets_at, Some(ts(1781448954)));
        assert_eq!(parsed.windows[1].used_percent, 45.0);
        assert_eq!(parsed.windows[1].resets_at, Some(ts(1781967354)));
    }

    #[test]
    fn full_shape_adds_slugified_extras_and_code_review() {
        let parsed = parse_usage(&fixture("codex_usage_full.json"), now(), None).unwrap();
        let ids: Vec<&str> = parsed.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "five-hour",
                "weekly",
                "codex-spark",
                "speech-weekly",
                "code-review"
            ]
        );
        let labels: Vec<&str> = parsed.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "5-hour",
                "Weekly",
                "Codex Spark 5-hour",
                "Speech Weekly",
                "Code review"
            ]
        );
        assert_eq!(parsed.plan.as_deref(), Some("Pro"));
        assert_eq!(parsed.windows[2].scope, Scope::Shared);
        assert_eq!(parsed.windows[2].used_percent, 10.0);
        assert_eq!(parsed.windows[3].used_percent, 5.0, "secondary-only weekly");
        assert_eq!(parsed.windows[4].scope, Scope::Tools);
        assert_eq!(parsed.windows[4].used_percent, 20.0);
    }

    #[test]
    fn a_single_weekly_primary_is_weekly_not_five_hour() {
        let parsed = parse_usage(&fixture("codex_usage_weekly_only.json"), now(), None).unwrap();
        assert_eq!(parsed.windows.len(), 1);
        assert_eq!(parsed.windows[0].id, "weekly");
        assert_eq!(parsed.windows[0].label, "Weekly");
        assert_eq!(parsed.plan.as_deref(), Some("Team"));
    }

    #[test]
    fn empty_response_is_a_protocol_error() {
        let err = parse_usage(&fixture("codex_usage_empty.json"), now(), None).unwrap_err();
        assert!(
            err.to_string()
                .contains("no usable rate-limit windows in response"),
            "{err}"
        );
        let err = parse_usage("not json", now(), None).unwrap_err();
        assert!(err.to_string().contains("cannot parse usage JSON"), "{err}");
    }

    #[test]
    fn swapped_primary_weekly_and_secondary_session_are_reordered() {
        let body = r#"{"plan_type":"plus","rate_limit":{
            "primary_window":{"used_percent":10,"limit_window_seconds":604800,"reset_at":1781967354},
            "secondary_window":{"used_percent":20,"limit_window_seconds":18000,"reset_at":1781448954}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(
            parsed
                .windows
                .iter()
                .map(|w| w.id.as_str())
                .collect::<Vec<_>>(),
            ["five-hour", "weekly"]
        );
        assert_eq!(parsed.windows[0].used_percent, 20.0);
        assert_eq!(parsed.windows[1].used_percent, 10.0);
    }

    #[test]
    fn limit_statuses_mark_the_tightest_window_only() {
        // limit_reached with nothing at 100%: only the tightest (90%) is limited.
        let body = r#"{"rate_limit":{"allowed":true,"limit_reached":true,
            "primary_window":{"used_percent":90,"limit_window_seconds":18000},
            "secondary_window":{"used_percent":20,"limit_window_seconds":604800}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows[0].status, WindowStatus::RateLimited);
        assert_eq!(
            parsed.windows[1].status,
            WindowStatus::Ok,
            "a 20% sibling is never falsely marked"
        );

        // allowed == false with a single 30% window: that window is limited.
        let body = r#"{"rate_limit":{"allowed":false,
            "secondary_window":{"used_percent":30,"limit_window_seconds":604800}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows.len(), 1);
        assert_eq!(parsed.windows[0].id, "weekly");
        assert_eq!(parsed.windows[0].status, WindowStatus::RateLimited);

        // 100% used is limited on its own; the sibling stays Ok even when the
        // group also says limit_reached.
        let body = r#"{"rate_limit":{"allowed":false,"limit_reached":true,
            "primary_window":{"used_percent":100,"limit_window_seconds":18000},
            "secondary_window":{"used_percent":20,"limit_window_seconds":604800}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows[0].status, WindowStatus::RateLimited);
        assert_eq!(parsed.windows[1].status, WindowStatus::Ok);

        // Percent above 100 clamps and limits.
        let body = r#"{"rate_limit":{"primary_window":{"used_percent":140,"limit_window_seconds":18000}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows[0].used_percent, 100.0);
        assert_eq!(parsed.windows[0].status, WindowStatus::RateLimited);
    }

    #[test]
    fn reset_fallbacks_prefer_reset_at_then_reset_after() {
        let body = r#"{"rate_limit":{
            "primary_window":{"used_percent":1,"limit_window_seconds":18000,"reset_after_seconds":3600},
            "secondary_window":{"used_percent":2,"limit_window_seconds":604800,"reset_at":0,"reset_after_seconds":7200}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(
            parsed.windows[0].resets_at,
            Some(now() + chrono::Duration::seconds(3600))
        );
        assert_eq!(
            parsed.windows[1].resets_at,
            Some(now() + chrono::Duration::seconds(7200)),
            "reset_at 0 falls through to reset_after_seconds"
        );

        let body =
            r#"{"rate_limit":{"primary_window":{"used_percent":1,"limit_window_seconds":18000}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows[0].resets_at, None);
    }

    #[test]
    fn non_standard_durations_get_generated_labels() {
        let body = r#"{"rate_limit":{
            "primary_window":{"used_percent":1,"limit_window_seconds":259200},
            "secondary_window":{"used_percent":2,"limit_window_seconds":5400}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        let labels: Vec<&str> = parsed.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["3-day", "90-min"]);

        let body =
            r#"{"rate_limit":{"primary_window":{"used_percent":1,"limit_window_seconds":7200}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows[0].label, "2-hour");
    }

    #[test]
    fn missing_durations_fall_back_to_the_slot_role() {
        let body = r#"{"rate_limit":{
            "primary_window":{"used_percent":1},
            "secondary_window":{"used_percent":2}}}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(
            parsed
                .windows
                .iter()
                .map(|w| w.id.as_str())
                .collect::<Vec<_>>(),
            ["five-hour", "weekly"]
        );
    }

    #[test]
    fn extra_groups_slugify_and_fall_back() {
        assert_eq!(slugify("Codex Spark"), "codex-spark");
        assert_eq!(slugify("  GPT--5  Codex! "), "gpt-5-codex");
        assert_eq!(slugify("!!!"), "");

        // Name from metered_feature when limit_name is absent.
        let body = r#"{"additional_rate_limits":[{"metered_feature":"codex_spark",
            "rate_limit":{"primary_window":{"used_percent":3,"limit_window_seconds":18000}}}]}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows[0].id, "codex-spark");
        assert_eq!(parsed.windows[0].label, "codex_spark 5-hour");

        // Neither name: the "extra" fallback.
        let body = r#"{"additional_rate_limits":[{"rate_limit":{
            "primary_window":{"used_percent":3,"limit_window_seconds":18000}}}]}"#;
        let parsed = parse_usage(body, now(), None).unwrap();
        assert_eq!(parsed.windows[0].id, "extra");
        assert_eq!(parsed.windows[0].label, "Extra 5-hour");
    }

    #[test]
    fn plan_formatting_table() {
        for (raw, expected) in [
            ("free", Some("Free")),
            ("go", Some("Go")),
            ("plus", Some("Plus")),
            ("pro", Some("Pro")),
            ("prolite", Some("Pro Lite")),
            ("promax", Some("Pro Max")),
            ("team", Some("Team")),
            ("business", Some("Business")),
            ("enterprise", Some("Enterprise")),
            ("edu", Some("Edu")),
            ("education", Some("Edu")),
            ("edu_plus", Some("Edu Plus")),
            ("edu_pro", Some("Edu Pro")),
            ("free_workspace", Some("Free Workspace")),
            (" PLUS ", Some("Plus")),
            ("unknown", None),
            ("guest", None),
            ("", None),
            ("some_new_plan", Some("Some New Plan")),
        ] {
            assert_eq!(
                format_plan(Some(raw)),
                expected.map(str::to_string),
                "{raw:?}"
            );
        }
        assert_eq!(format_plan(None), None);
    }

    #[test]
    fn plan_prefers_the_response_then_the_token_claim() {
        let body = r#"{"plan_type":"plus","rate_limit":{"primary_window":{"used_percent":1,"limit_window_seconds":18000}}}"#;
        let parsed = parse_usage(body, now(), Some("pro")).unwrap();
        assert_eq!(parsed.plan.as_deref(), Some("Plus"));

        let body =
            r#"{"rate_limit":{"primary_window":{"used_percent":1,"limit_window_seconds":18000}}}"#;
        let parsed = parse_usage(body, now(), Some("prolite")).unwrap();
        assert_eq!(parsed.plan.as_deref(), Some("Pro Lite"));

        // "unknown" in the response does not block the token fallback.
        let body = r#"{"plan_type":"unknown","rate_limit":{"primary_window":{"used_percent":1,"limit_window_seconds":18000}}}"#;
        let parsed = parse_usage(body, now(), Some("team")).unwrap();
        assert_eq!(parsed.plan.as_deref(), Some("Team"));
    }

    #[test]
    fn adapter_sends_bearer_and_account_headers_to_the_wham_url() {
        let home = TempHome::new();
        home.write_auth(r#"{"tokens":{"access_token":"good-token","account_id":"acct-123"}}"#);
        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let adapter = Codex::with_http(home.path(), None, Box::new(http.clone()));
        assert_eq!(adapter.id(), "codex");
        let windows = adapter.usage().unwrap();
        assert_eq!(windows.len(), 2);
        assert_eq!(adapter.plan().as_deref(), Some("Plus"));

        let seen = http.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            seen[0].url, "https://chatgpt.com/backend-api/wham/usage",
            "the default endpoint"
        );
        assert!(seen[0]
            .headers
            .contains(&("Authorization", "Bearer good-token".to_string())));
        assert!(seen[0]
            .headers
            .contains(&("ChatGPT-Account-Id", "acct-123".to_string())));
        assert!(seen[0]
            .headers
            .contains(&("Accept", "application/json".to_string())));
        assert!(
            !seen[0].url.contains("good-token"),
            "the token never travels in the URL"
        );
    }

    #[test]
    fn same_adapter_picks_up_a_refreshed_token_on_the_next_poll() {
        let home = TempHome::new();
        home.write_auth(&auth_with_token("token-a"));
        let bodies = Arc::new(StdMutex::new(vec![
            fixture("codex_usage.json"),
            fixture("codex_usage.json"),
        ]));
        struct QueueHttp {
            bodies: Arc<StdMutex<Vec<String>>>,
            seen: StdMutex<Vec<String>>,
        }
        impl Http for QueueHttp {
            fn send(&self, request: &Request) -> Result<crate::http::Response> {
                let auth = request
                    .headers
                    .iter()
                    .find(|(name, _)| *name == "Authorization")
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default();
                self.seen.lock().unwrap().push(auth);
                let mut bodies = self.bodies.lock().unwrap();
                if bodies.is_empty() {
                    return Err(Error::Other("no response queued".into()));
                }
                Ok(crate::http::Response::ok(bodies.remove(0)))
            }
        }
        let http = Arc::new(QueueHttp {
            bodies,
            seen: StdMutex::new(Vec::new()),
        });
        let adapter = Codex::with_http(home.path(), None, Box::new(http.clone()));
        adapter.usage().unwrap();
        home.write_auth(&auth_with_token("token-b"));
        adapter.usage().unwrap();
        assert_eq!(
            http.seen.lock().unwrap().clone(),
            ["Bearer token-a", "Bearer token-b"],
            "the Codex CLI's refresh is picked up without recreating the adapter"
        );
    }

    #[test]
    fn missing_auth_file_is_no_key_and_never_touches_the_network() {
        let home = TempHome::new();
        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let adapter = Codex::with_http(home.path(), None, Box::new(http.clone()));
        let err = adapter.usage().unwrap_err();
        assert!(matches!(err, Error::NoKey { .. }), "{err}");
        assert!(err.to_string().contains("codex login"), "{err}");
        assert!(err.to_string().contains("CODEX_HOME"), "{err}");
        assert!(http.seen().is_empty());
    }

    #[test]
    fn api_key_only_auth_is_the_clear_diagnostic_without_a_request() {
        for contents in [
            r#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-synthetic"}"#,
            r#"{"OPENAI_API_KEY":"sk-synthetic","tokens":{"access_token":null}}"#,
            r#"{"OPENAI_API_KEY":"sk-synthetic","tokens":null}"#,
        ] {
            let home = TempHome::new();
            home.write_auth(contents);
            let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
            let adapter = Codex::with_http(home.path(), None, Box::new(http.clone()));
            let err = adapter.usage().unwrap_err();
            assert_eq!(err.to_string(), API_KEY_MESSAGE, "{contents}");
            assert!(
                http.seen().is_empty(),
                "nothing is sent for an API-key login"
            );
        }
    }

    #[test]
    fn expired_access_token_errors_before_any_request() {
        let home = TempHome::new();
        let token = make_jwt(json!({"exp": 1000}));
        home.write_auth(&auth_with_token(&token));
        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let adapter = Codex::with_http(home.path(), None, Box::new(http.clone()));
        let err = adapter.usage().unwrap_err();
        assert_eq!(err.to_string(), EXPIRED_MESSAGE);
        assert!(
            !err.to_string().contains(&token),
            "the token never appears in the error"
        );
        assert!(http.seen().is_empty(), "no request with an expired token");
    }

    #[test]
    fn malformed_auth_is_a_protocol_error_without_token_values() {
        let home = TempHome::new();
        home.write_auth(r#"{"tokens":{"access_token":"SECRETTOKEN""#);
        let adapter = Codex::with_http(
            home.path(),
            None,
            Box::new(MockHttp::ok(&fixture("codex_usage.json"))),
        );
        let err = adapter.usage().unwrap_err();
        assert!(err.to_string().contains("cannot parse auth.json"), "{err}");
        assert!(!err.to_string().contains("SECRETTOKEN"), "{err}");

        // Valid JSON, but no tokens at all.
        home.write_auth(r#"{"auth_mode":"chatgpt"}"#);
        let err = adapter.usage().unwrap_err();
        assert!(err.to_string().contains("no access token"), "{err}");
    }

    #[test]
    fn only_a_top_level_setting_can_route_codex_credentials() {
        let home = TempHome::new();
        home.write_auth(&auth_with_token("synthetic"));
        let mut urls = vec![];
        for config in [
            "[mcp_servers.demo.env]\nchatgpt_base_url = 'https://nested.example'\n",
            "developer_instructions = '''\nchatgpt_base_url = 'https://text.example'\n'''\n",
        ] {
            home.write_config(config);
            let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
            Codex::with_http(home.path(), None, Box::new(http.clone()))
                .usage()
                .unwrap();
            let seen = http.seen();
            assert!(seen[0]
                .headers
                .iter()
                .any(|(name, _)| *name == "Authorization"));
            urls.push(seen[0].url.clone());
        }
        assert_eq!(urls, vec!["https://chatgpt.com/backend-api/wham/usage"; 2]);
    }

    #[test]
    fn config_toml_and_explicit_override_drive_the_url() {
        let home = TempHome::new();
        home.write_auth(&auth_with_token("tok"));
        home.write_config("chatgpt_base_url = \"https://proxy.example\"\n");

        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let adapter = Codex::with_http(home.path(), None, Box::new(http.clone()));
        adapter.usage().unwrap();
        assert_eq!(
            http.seen()[0].url,
            "https://proxy.example/api/codex/usage",
            "config.toml base, non-backend-api path style"
        );

        let http = Arc::new(MockHttp::ok(&fixture("codex_usage.json")));
        let adapter = Codex::with_http(
            home.path(),
            Some("https://override.example/base/"),
            Box::new(http.clone()),
        );
        adapter.usage().unwrap();
        assert_eq!(
            http.seen()[0].url,
            "https://override.example/base/api/codex/usage",
            "the explicit override beats config.toml"
        );
    }

    #[test]
    fn unauthorized_maps_to_the_session_refresh_hint() {
        let home = TempHome::new();
        home.write_auth(&auth_with_token("tok"));
        let http = MockHttp::with(401, r#"{"error":"unauthorized"}"#);
        let adapter = Codex::with_http(home.path(), None, Box::new(http));
        let err = adapter.usage().unwrap_err();
        assert!(
            matches!(err, Error::Unauthorized { status: 401, .. }),
            "{err}"
        );
        assert!(
            err.to_string().contains("session token was rejected"),
            "{err}"
        );
        assert!(err.to_string().contains("codex login"), "{err}");
        assert!(!err.to_string().contains("environment variable"), "{err}");
    }

    #[test]
    fn has_local_login_and_has_auth_file() {
        let home = TempHome::new();
        assert!(!has_auth_file(home.path()));
        assert!(!has_local_login(home.path()));

        home.write_auth(r#"{"OPENAI_API_KEY":"sk-synthetic"}"#);
        assert!(has_auth_file(home.path()), "file exists (API-key login)");
        assert!(!has_local_login(home.path()), "but no ChatGPT login");

        home.write_auth(&auth_with_token("tok"));
        assert!(has_local_login(home.path()));

        home.write_auth("{broken");
        assert!(has_auth_file(home.path()));
        assert!(!has_local_login(home.path()));
    }
}
