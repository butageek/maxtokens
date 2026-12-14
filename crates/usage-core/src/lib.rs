//! `usage-core` — everything MaxTokens does except the terminal and the tray.
//!
//! * [`model`] — the normalized [`model::Usage`] / [`model::QuotaWindow`] every
//!   adapter maps onto, and the JSON the CLI prints and the UI renders.
//! * [`provider::Provider`] — the adapter trait; [`providers`] holds the
//!   adapters (OpenCode Go, z.ai GLM Coding Plan, OpenAI Codex) and the factory that builds
//!   them from a key lookup — the environment ([`keys`]) for the CLI, the
//!   environment then the OS credential store ([`keystore`]) for the tray app.
//! * [`http`] — the transport (`ureq`, blocking, `User-Agent: maxtokens/<version>`),
//!   behind a trait so parsers are tested from fixtures with no network.
//! * [`scheduler::Scheduler`] — one std thread per provider on its own
//!   interval, keeping the last good reading when a refresh fails.
//!
//! Parsers are unit-tested from hand-written fixtures in `fixtures/*.json`.
//! If a provider changes its API, write the new shape as a fixture first.

pub mod error;
pub mod http;
pub mod keys;
pub mod keystore;
pub mod model;
pub mod provider;
pub mod providers;
pub mod scheduler;

pub use error::{Error, Result};
pub use model::{Provider, QuotaWindow, Usage};
pub use scheduler::Scheduler;

/// Short, one-line summary for tooltips and the watch table:
/// `"5-hour 78% left · weekly 75% · MCP monthly 55%"`.
pub fn summarize(usage: &Usage) -> String {
    if usage.windows.is_empty() {
        return match &usage.error {
            Some(_) => "no reading".to_string(),
            None => "no data".to_string(),
        };
    }
    usage
        .windows
        .iter()
        .map(|w| {
            let pct = w.remaining_percent.round() as i64;
            if w.is_limited() {
                format!("{} LIMITED", w.label)
            } else {
                format!("{} {pct}% left", w.label)
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Scope, WindowStatus};
    use std::time::Duration;

    #[test]
    fn summarize_lists_every_window() {
        let mut u = Usage::empty(Provider::Zai, Duration::from_secs(60));
        assert_eq!(summarize(&u), "no data");
        u.error = Some("x".into());
        assert_eq!(summarize(&u), "no reading");
        u.error = None;
        u.windows = vec![
            QuotaWindow::new("five-hour", "5-hour", 22.4, Scope::Shared),
            QuotaWindow::new("weekly", "Weekly", 100.0, Scope::Shared),
            QuotaWindow::new("mcp", "MCP monthly", 45.0, Scope::Tools)
                .status(WindowStatus::RateLimited),
            QuotaWindow::new("monthly", "Monthly", 50.0, Scope::Shared)
                .status(WindowStatus::Unknown),
        ];
        assert_eq!(
            summarize(&u),
            "5-hour 78% left · Weekly LIMITED · MCP monthly LIMITED · Monthly 50% left"
        );
    }
}
