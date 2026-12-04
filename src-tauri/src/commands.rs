//! The commands the panel page calls (`ui/src/ipc.ts` is the typed other
//! end). Thin: each one reads or moves the [`Shell`] state; the work lives in
//! [`host`] and [`update`], which have no Tauri types and are unit-tested.
//!
//! Blocking network calls never run on the UI thread: `test_key` is the only
//! command that waits on the network, and it does so on a blocking-pool thread.
//!
//! Keys travel one way — into the OS credential store — and never come back:
//! [`get_keys`] and [`set_key`] return a [`KeysView`] (flags, not values).

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use usage_core::keystore::{self, KeyInfo};
use usage_core::model::{Provider, Usage};

use crate::app::{push_readings, Shell};
use crate::host::Host;
use crate::update::{self, UpdateView};

type Rtauri = tauri::Wry;

/// What the page renders: every reading plus why nothing could be polled.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    pub usage: Vec<Usage>,
    /// The tray's startup error (`host.startup_error`), if any.
    pub startup_error: Option<String>,
}

pub fn snapshot(host: &Host) -> Snapshot {
    Snapshot {
        usage: host.readings(),
        startup_error: host.startup_error.clone(),
    }
}

#[tauri::command]
pub fn get_usage(shell: State<'_, Shell>) -> Snapshot {
    snapshot(&shell.host)
}

/// The panel's refresh button: poll every provider now. Returns the readings
/// as they are (the fresh ones arrive through the `maxtokens:usage` event).
#[tauri::command]
pub fn refresh(app: AppHandle<Rtauri>, shell: State<'_, Shell>) -> Snapshot {
    shell.host.refresh();
    push_readings(&app, true);
    snapshot(&shell.host)
}

/// What the settings view shows about keys: where saved ones live and, per
/// provider, whether one is saved or comes from the environment — never a
/// key.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeysView {
    /// "Windows Credential Manager" — the store's own description.
    pub store: &'static str,
    pub keys: Vec<KeyInfo>,
}

fn keys_view(host: &Host) -> usage_core::Result<KeysView> {
    Ok(KeysView {
        store: host.keys().description(),
        keys: keystore::infos(host.keys())?,
    })
}

#[tauri::command]
pub async fn get_keys(shell: State<'_, Shell>) -> std::result::Result<KeysView, String> {
    let host = Arc::clone(&shell.host);
    tauri::async_runtime::spawn_blocking(move || keys_view(&host))
        .await
        .map_err(|e| format!("reading keys did not finish: {e}"))?
        .map_err(err)
}

/// Saves the key for `provider` (trimming it) and starts polling with it.
/// Refused while the provider's environment variable is set: it wins, so a
/// saved key would never be used.
#[tauri::command]
pub async fn set_key(
    app: AppHandle<Rtauri>,
    shell: State<'_, Shell>,
    provider: String,
    key: String,
) -> std::result::Result<KeysView, String> {
    let provider = parse_provider(&provider)?;
    if usage_core::keys::from_env(provider).is_some() {
        return Err(format!(
            "{} is set in the environment and takes precedence — unset it to use a saved key",
            usage_core::keys::key_var(provider)
        ));
    }
    let key = keystore::validate(&key).map_err(err)?;
    let host = Arc::clone(&shell.host);
    let view = tauri::async_runtime::spawn_blocking(move || {
        host.keys().set(provider, &key)?;
        host.reconfigure()?;
        keys_view(&host)
    })
    .await
    .map_err(|e| format!("saving the key did not finish: {e}"))?
    .map_err(err)?;
    push_readings(&app, true);
    Ok(view)
}

/// Removes the saved key for `provider` and stops polling it.
#[tauri::command]
pub async fn remove_key(
    app: AppHandle<Rtauri>,
    shell: State<'_, Shell>,
    provider: String,
) -> std::result::Result<KeysView, String> {
    let provider = parse_provider(&provider)?;
    let host = Arc::clone(&shell.host);
    let view = tauri::async_runtime::spawn_blocking(move || {
        host.keys().delete(provider)?;
        host.reconfigure()?;
        keys_view(&host)
    })
    .await
    .map_err(|e| format!("removing the key did not finish: {e}"))?
    .map_err(err)?;
    push_readings(&app, true);
    Ok(view)
}

/// The settings view's "Test": one request with `key` (a blank `key` tests
/// the saved one), nothing saved. The outcome is a reading — `windows` when
/// the key works, `error` when the provider rejected it — so a bad key is an
/// answer, not a failed command.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TestResult {
    pub windows: Vec<usage_core::QuotaWindow>,
    /// Short summary when the key works: "5-hour 78% left · Weekly 75%".
    pub summary: Option<String>,
    /// Why it did not, in the provider's words.
    pub error: Option<String>,
    pub plan: Option<String>,
}

#[tauri::command]
pub async fn test_key(
    shell: State<'_, Shell>,
    provider: String,
    key: String,
) -> std::result::Result<TestResult, String> {
    let provider = parse_provider(&provider)?;
    let host = Arc::clone(&shell.host);
    let usage = tauri::async_runtime::spawn_blocking(move || host.test_key(provider, &key))
        .await
        .map_err(|e| format!("the key test did not finish: {e}"))?
        .map_err(err)?;
    Ok(TestResult::from(usage))
}

impl From<Usage> for TestResult {
    fn from(usage: Usage) -> TestResult {
        TestResult {
            summary: (!usage.windows.is_empty()).then(|| usage_core::summarize(&usage)),
            error: usage.error.clone(),
            plan: usage.plan.clone(),
            windows: usage.windows,
        }
    }
}

/// The releases page in the default browser (the tray's "Releases page").
#[tauri::command]
pub async fn open_releases_page(app: AppHandle<Rtauri>) -> std::result::Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_releases(&app))
        .await
        .map_err(|e| format!("opening the releases page did not finish: {e}"))?
}

pub fn open_releases(app: &AppHandle<Rtauri>) -> std::result::Result<(), String> {
    app.opener()
        .open_url(update::RELEASES_URL, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Tray's "Check for updates…": the answer arrives through the
/// `maxtokens:update` event.
#[tauri::command]
pub fn check_for_updates(app: AppHandle<Rtauri>) {
    update::check_in_background(&app.state::<Shell>().updates);
}

#[tauri::command]
pub fn get_update_state(shell: State<'_, Shell>) -> UpdateView {
    update::view(&shell.updates.state())
}

/// Tray's "Install update vX": runs the official installer, which stops and
/// relaunches this process.
#[tauri::command]
pub async fn install_update(app: AppHandle<Rtauri>) -> std::result::Result<(), String> {
    let updates = Arc::clone(&app.state::<Shell>().updates);
    tauri::async_runtime::spawn_blocking(move || update::install_in_background(&updates))
        .await
        .map_err(|e| format!("starting the update installer did not finish: {e}"))?
}

// ------------------------------------------------------ the settings window ---

/// The flyout's gear and empty state, the tray's "Settings": bring the
/// settings window up (`app.rs` `open_settings` creates it on first use).
#[tauri::command]
pub async fn open_settings(app: AppHandle<Rtauri>) -> std::result::Result<(), String> {
    crate::app::open_settings(app).await
}

/// The settings page's first paint: the shell shows the window it built
/// hidden (`app.rs` `settings_ready`).
#[tauri::command]
pub fn settings_ready(window: tauri::WebviewWindow<Rtauri>) {
    crate::app::settings_ready(&window);
}

/// Syncs the user's chosen theme (`"system"`, `"light"`, `"dark"`) to the
/// native settings window chrome (title bar).
#[tauri::command]
pub fn set_theme(app: AppHandle<Rtauri>, theme: String) {
    crate::app::set_theme(&app, &theme);
}

// ------------------------------------------------------------ the flyout ---
// The page knows what the shell cannot always see inside WebView2: whether a
// text field has focus, when the WebView2 document blurs, and how tall its
// content laid out. Where the pointer is, the watchdog reads for itself (`app.rs`).

/// A text field in the page has (`editing`) or lost focus: the shell keeps
/// an unfocused flyout up for a field in use (`app.rs`, `flyout.rs`).
#[tauri::command]
pub fn panel_editing(app: AppHandle<Rtauri>, editing: bool) {
    crate::app::panel_editing(&app, editing);
}

/// The flyout webview lost focus (`window.blur`): close if the window no
/// longer holds the foreground and the click was not on the tray icon.
#[tauri::command]
pub fn panel_blur(app: AppHandle<Rtauri>) {
    crate::app::panel_blur(&app);
}

/// The page's content is `height` logical px tall: the flyout is sized to
/// fit it (within the monitor's work area) — `app.rs` `layout`.
#[tauri::command]
pub fn set_panel_height(app: AppHandle<Rtauri>, height: f64) {
    crate::app::set_panel_height(&app, height);
}

/// Esc in the page: close the flyout.
#[tauri::command]
pub fn close_panel(app: AppHandle<Rtauri>) {
    crate::app::close_panel(&app);
}

fn parse_provider(id: &str) -> std::result::Result<Provider, String> {
    id.parse()
        .map_err(|e: usage_core::model::UnknownProvider| e.to_string())
}

fn err(e: usage_core::Error) -> String {
    e.to_string()
}

// The pure halves, on every host that can build the crate (CI's Windows job).
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use usage_core::keystore::MemoryStore;
    use usage_core::model::{QuotaWindow, Scope};
    use usage_core::Error;

    #[test]
    fn providers_parse_or_name_the_alternatives() {
        assert_eq!(parse_provider("zai").unwrap(), Provider::Zai);
        assert_eq!(
            parse_provider(" opencode-go ").unwrap(),
            Provider::OpenCodeGo
        );
        let e = parse_provider("nope").unwrap_err();
        assert!(
            e.contains("unknown provider `nope`") && e.contains("opencode-go, zai"),
            "{e}"
        );
    }

    #[test]
    fn errors_are_sentences() {
        assert_eq!(err(Error::Other("boom".into())), "boom");
    }

    #[test]
    fn a_test_result_is_the_reading_flattened() {
        let mut usage = Usage::empty(Provider::Zai, std::time::Duration::from_secs(60));
        usage.windows = vec![QuotaWindow::new("five-hour", "5-hour", 22.0, Scope::Shared)];
        usage.plan = Some("Pro".into());
        usage.fetched_at = Some(Utc::now());
        let t = TestResult::from(usage);
        assert_eq!(t.summary.as_deref(), Some("5-hour 78% left"));
        assert!(t.error.is_none());
        assert_eq!(t.plan.as_deref(), Some("Pro"));
        assert_eq!(t.windows.len(), 1);

        let mut usage = Usage::empty(Provider::Zai, std::time::Duration::from_secs(60));
        usage.error = Some("zai: the API key was rejected (HTTP 401)".into());
        let t = TestResult::from(usage);
        assert!(t.summary.is_none() && t.windows.is_empty());
        assert!(t.error.as_deref().unwrap().contains("rejected"));
    }

    #[test]
    fn a_snapshot_holds_every_reading_and_the_startup_error() {
        let host = crate::host::Host::with_http(
            Arc::new(Offline),
            Arc::new(MemoryStore::with(&[(Provider::Zai, "k")])),
        )
        .unwrap();
        host.wait_first_round(std::time::Duration::from_secs(5));
        let snap = snapshot(&host);
        assert_eq!(snap.usage.len(), 1);
        assert!(snap.startup_error.is_none());
        assert!(snap.usage[0].error.is_some());
        let json = serde_json::to_string(&snap).unwrap();
        assert!(
            json.starts_with("{\"usage\":[{\"provider\":\"zai\""),
            "{json}"
        );
    }

    struct Offline;
    impl usage_core::http::Http for Offline {
        fn get(
            &self,
            _request: &usage_core::http::Request,
        ) -> usage_core::Result<usage_core::http::Response> {
            Err(Error::Other("offline".into()))
        }
    }
}
