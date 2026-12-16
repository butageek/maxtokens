//! `maxtokens-cli` — the command line face of MaxTokens.
//!
//! Keys come from the environment (`OPENCODE_GO_API_KEY`, `ZAI_API_KEY`);
//! every provider whose variable is set is queried. Local-CLI providers are
//! the exception: Codex reads `~/.codex/auth.json` (or `$CODEX_HOME`), and
//! Antigravity runs the official `agy usage --json` command (CLI 1.5.22+).
//! Exit codes: `0` every provider answered, `1` at least one provider failed
//! (the JSON still carries the error), `2` nothing to do or bad input.

mod format;
mod run;

use std::time::Duration;

use clap::{Parser, ValueEnum};
use usage_core::model::Provider;

#[derive(Parser)]
#[command(
    name = "maxtokens-cli",
    version,
    about = "See your limits before you hit them — AI coding-plan quotas in one glance.",
    long_about = "See your limits before you hit them.\n\n\
        Reads the quota windows of your AI coding plans (OpenCode Go, z.ai GLM Coding Plan, \
        OpenAI Codex, Google Antigravity) from their usage APIs and prints them as a table or JSON.\n\n\
        Keys come from environment variables — a provider is queried when its variable is set:\n\n  \
        OPENCODE_GO_API_KEY   OpenCode Go (opencode.ai)\n  \
        ZAI_API_KEY           z.ai GLM Coding Plan, api.z.ai (ZAI_API_BASE overrides the host)\n  \
        CODEX_HOME            OpenAI Codex — no key variable: the Codex CLI login in \
        ~/.codex/auth.json (or $CODEX_HOME/auth.json) is read read-only; \
        CODEX_API_BASE overrides the host\n  \
        ANTIGRAVITY_HOME      Google Antigravity — no key variable: uses the official \
        `agy usage --json` command (Antigravity CLI 1.5.22+); login folder ~/.gemini\n\n\
        Windows: setx ZAI_API_KEY <key> (then open a new terminal).\n\n\
        Exit codes: 0 all providers answered · 1 a provider failed · 2 nothing configured or bad input."
)]
struct Cli {
    /// Print the normalized usage as a JSON array (one object per provider)
    #[arg(short, long)]
    json: bool,

    /// Re-print the table every --interval seconds
    #[arg(short, long)]
    watch: bool,

    /// Poll interval in seconds for --watch
    #[arg(short, long, default_value_t = 60, value_name = "SECONDS", value_parser = clap::value_parser!(u64).range(usage_core::model::MIN_INTERVAL_SECS..))]
    interval: u64,

    /// Only query these providers (repeatable); default: every provider whose key variable is set, plus Codex/Antigravity when signed in locally
    #[arg(short, long = "provider", value_name = "ID", value_enum)]
    providers: Vec<ProviderArg>,
}

/// clap-facing copy of the provider enum (kebab-case ids on the command line).
#[derive(Clone, Copy, Debug, ValueEnum)]
enum ProviderArg {
    /// OpenCode Go (opencode.ai) — OPENCODE_GO_API_KEY
    OpencodeGo,
    /// z.ai GLM Coding Plan, international site (api.z.ai) — ZAI_API_KEY
    Zai,
    /// OpenAI Codex (ChatGPT subscription) — the Codex CLI login (~/.codex/auth.json or $CODEX_HOME), read read-only
    Codex,
    /// Google Antigravity — the official `agy usage --json` command (CLI 1.5.22+), read-only
    Antigravity,
}

impl From<ProviderArg> for Provider {
    fn from(arg: ProviderArg) -> Provider {
        match arg {
            ProviderArg::OpencodeGo => Provider::OpenCodeGo,
            ProviderArg::Zai => Provider::Zai,
            ProviderArg::Codex => Provider::Codex,
            ProviderArg::Antigravity => Provider::Antigravity,
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let ids: Vec<Provider> = cli.providers.iter().map(|p| (*p).into()).collect();
    let code = run::read(run::ReadOptions {
        json: cli.json,
        watch: cli.watch,
        interval: Duration::from_secs(cli.interval),
        ids: if ids.is_empty() { None } else { Some(ids) },
    });
    std::process::exit(code);
}
