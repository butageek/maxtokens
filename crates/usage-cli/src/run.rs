//! What the CLI does. Returns an exit code; data goes to stdout, problems to
//! stderr.

use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

use chrono::Utc;
use usage_core::http::UreqHttp;
use usage_core::keys;
use usage_core::model::Provider;
use usage_core::providers::{build_jobs, fetch_all, Job};
use usage_core::{Error, Usage};

pub const EXIT_OK: i32 = 0;
pub const EXIT_PROVIDER_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

pub struct ReadOptions {
    pub json: bool,
    pub watch: bool,
    pub interval: Duration,
    pub ids: Option<Vec<Provider>>,
}

/// `maxtokens-cli [--json] [--watch] [--provider ID]`
pub fn read(opts: ReadOptions) -> i32 {
    let http = match UreqHttp::shared() {
        Ok(h) => h,
        Err(e) => return fail(&e),
    };
    let jobs = match build_jobs(http, opts.ids.as_deref()) {
        Ok(j) => j,
        Err(e) => return fail(&e),
    };
    if jobs.is_empty() {
        let vars: Vec<&str> = Provider::ALL
            .iter()
            .filter_map(|p| keys::key_var(*p))
            .collect();
        eprintln!(
            "maxtokens-cli: no providers configured. Set an API key — {} (Windows: `setx <VAR> <key>`, then open a new terminal) — or sign in locally: Codex CLI (`codex login`; ~/.codex/auth.json or $CODEX_HOME) or Antigravity (`agy usage --json`, CLI 1.5.22+).",
            vars.join(", ")
        );
        return EXIT_USAGE;
    }
    if opts.watch {
        watch(&jobs, opts.json, opts.interval)
    } else {
        let readings = fetch_all(&jobs);
        print_readings(&readings, opts.json, Utc::now());
        exit_code(&readings)
    }
}

fn fail(error: &Error) -> i32 {
    eprintln!("maxtokens-cli: {error}");
    EXIT_USAGE
}

fn exit_code(readings: &[Usage]) -> i32 {
    if readings.iter().all(|u| u.error.is_none()) {
        EXIT_OK
    } else {
        EXIT_PROVIDER_FAILED
    }
}

fn print_readings(readings: &[Usage], json: bool, now: chrono::DateTime<Utc>) {
    let mut out = std::io::stdout().lock();
    if json {
        let _ = serde_json::to_writer_pretty(&mut out, readings);
        let _ = out.write_all(b"\n");
    } else {
        let _ = write!(
            out,
            "MaxTokens — {}\n{}",
            crate::format::stamp(now),
            crate::format::table(readings, now)
        );
    }
    let _ = out.flush();
}

/// `--watch [--interval N]`: fetch all providers, print the block, sleep the
/// rest of the interval, repeat. On a terminal the previous block is
/// overwritten in place (cursor up); piped output gets one block per tick.
fn watch(jobs: &[Job], json: bool, interval: Duration) -> i32 {
    let in_place = std::io::stdout().is_terminal();
    let mut previous_lines = 0usize;
    loop {
        let started = Instant::now();
        let readings = fetch_all(jobs);
        let now = Utc::now();
        if in_place {
            if previous_lines > 0 {
                print!("\x1b[{}A\x1b[J", previous_lines);
            }
            // `table()` ends with a newline; the JSON does not. Normalize so the
            // cursor-up count matches exactly what we print (never trim JSON).
            let mut text = if json {
                serde_json::to_string_pretty(&readings).unwrap_or_default()
            } else {
                format!(
                    "{}\n{}",
                    crate::format::stamp(now),
                    crate::format::table(&readings, now)
                )
            };
            if text.ends_with('\n') {
                text.pop();
            }
            previous_lines = text.chars().filter(|c| *c == '\n').count() + 1;
            println!("{text}");
            let _ = std::io::stdout().flush();
        } else {
            print_readings(&readings, json, now);
        }
        let elapsed = started.elapsed();
        if elapsed < interval {
            std::thread::sleep(interval - elapsed);
        }
    }
}
