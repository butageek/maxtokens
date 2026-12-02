//! `maxtokens` — the command line face of MaxTokens.
//!
//! Exit codes: `0` every provider answered, `1` at least one provider failed
//! (the JSON still carries the error), `2` nothing to do or bad input.

mod format;
mod run;

use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use usage_core::model::Provider;

#[derive(Parser)]
#[command(
    name = "maxtokens",
    version,
    about = "See your limits before you hit them — AI coding-plan quotas in one glance.",
    long_about = "See your limits before you hit them.\n\n\
        Reads the quota windows of your AI coding plans (OpenCode Go, z.ai GLM Coding Plan on \
        both sites) from their usage APIs and prints them as a table or JSON.\n\n\
        API keys live in the OS credential store, never in a file. Set one with:\n\n  \
        maxtokens login <provider>      # reads the key from stdin\n\n\
        Providers: opencode-go, zai, zai-cn. Config: <config dir>/maxtokens/config.toml.\n\n\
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
    #[arg(short, long, default_value_t = 60, value_name = "SECONDS", value_parser = clap::value_parser!(u64).range(5..))]
    interval: u64,

    /// Only query these providers (repeatable); replaces the config file's list
    #[arg(short, long = "provider", value_name = "ID", value_enum)]
    providers: Vec<ProviderArg>,

    /// Config file path [default: <config dir>/maxtokens/config.toml]
    #[arg(short, long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Read the API key for PROVIDER from stdin and store it in the OS credential store
    Login {
        /// Provider to log in to
        #[arg(value_enum)]
        provider: ProviderArg,
    },
    /// Delete the stored API key for PROVIDER
    Logout {
        /// Provider to log out of
        #[arg(value_enum)]
        provider: ProviderArg,
    },
    /// List the known providers and whether a key is stored
    Providers,
}

/// clap-facing copy of the provider enum (kebab-case ids on the command line).
#[derive(Clone, Copy, Debug, ValueEnum)]
enum ProviderArg {
    /// OpenCode Go (opencode.ai)
    OpencodeGo,
    /// z.ai GLM Coding Plan, international site (api.z.ai)
    Zai,
    /// GLM Coding Plan, China site (open.bigmodel.cn)
    ZaiCn,
}

impl From<ProviderArg> for Provider {
    fn from(arg: ProviderArg) -> Provider {
        match arg {
            ProviderArg::OpencodeGo => Provider::OpenCodeGo,
            ProviderArg::Zai => Provider::Zai,
            ProviderArg::ZaiCn => Provider::ZaiCn,
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let interval = Duration::from_secs(cli.interval);
    let ids: Vec<Provider> = cli.providers.iter().map(|p| (*p).into()).collect();
    let code = match cli.command {
        Some(Command::Login { provider }) => run::login(provider.into(), cli.config.as_deref()),
        Some(Command::Logout { provider }) => run::logout(provider.into(), cli.config.as_deref()),
        Some(Command::Providers) => run::providers(cli.config.as_deref()),
        None => run::read(run::ReadOptions {
            json: cli.json,
            watch: cli.watch,
            interval,
            ids: if ids.is_empty() { None } else { Some(ids) },
            config: cli.config.as_deref(),
        }),
    };
    std::process::exit(code);
}
