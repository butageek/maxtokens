//! What each subcommand does. Everything returns an exit code; messages go
//! to stdout (data) or stderr (problems).

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::Utc;
use usage_core::config::Config;
use usage_core::http::UreqHttp;
use usage_core::model::{Provider, DEFAULT_INTERVAL_SECS};
use usage_core::providers::{build_jobs, fetch_all};
use usage_core::secrets::{clean_key, KeyringStore, SecretStore};
use usage_core::{Error, Usage};

pub const EXIT_OK: i32 = 0;
pub const EXIT_PROVIDER_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

pub struct ReadOptions<'a> {
    pub json: bool,
    pub watch: bool,
    pub interval: Duration,
    pub ids: Option<Vec<Provider>>,
    pub config: Option<&'a Path>,
}

fn load_config(path: Option<&Path>) -> Result<(Config, PathBuf), Error> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => Config::default_path()?,
    };
    let config = Config::load(&path)?;
    Ok((config, path))
}

fn fail(error: &Error) -> i32 {
    eprintln!("maxtokens: {error}");
    EXIT_USAGE
}

/// `maxtokens [--json] [--watch]`
pub fn read(opts: ReadOptions) -> i32 {
    let (config, _config_path) = match load_config(opts.config) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    let http = match UreqHttp::shared() {
        Ok(h) => h,
        Err(e) => return fail(&e),
    };
    let jobs = match build_jobs(&config, &KeyringStore, http, opts.ids.as_deref()) {
        Ok(j) => j,
        Err(e) => return fail(&e),
    };
    if jobs.is_empty() {
        eprintln!(
            "maxtokens: no providers configured. Run `maxtokens login <provider>` to add one \
             (providers: {}). Config file: {}",
            Provider::ALL
                .iter()
                .map(|p| p.id())
                .collect::<Vec<_>>()
                .join(", "),
            opts.config
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| Config::default_path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default())
        );
        return EXIT_USAGE;
    }

    if opts.watch {
        return watch(&jobs, opts.json, opts.interval);
    }
    let readings = fetch_all(&jobs);
    print_readings(&readings, opts.json, Utc::now());
    exit_code(&readings)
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

/// `maxtokens --watch [--interval N]`: fetch all providers, print the block,
/// sleep the rest of the interval, repeat. On a terminal the previous block is
/// overwritten in place (cursor up), so the table stays put; piped output gets
/// one block per tick.
fn watch(jobs: &[usage_core::providers::Job], json: bool, interval: Duration) -> i32 {
    let ticker = std::io::stderr().is_terminal(); // keep stdout clean for piping
    let mut previous_lines = 0usize;
    loop {
        let started = Instant::now();
        let readings = fetch_all(jobs);
        let now = Utc::now();
        if ticker {
            if previous_lines > 0 {
                // Move the cursor back up over the previous block and clear it.
                print!("\x1b[{}A\x1b[J", previous_lines);
            }
            let mut text = if json {
                serde_json::to_string_pretty(&readings).unwrap_or_default()
            } else {
                format!(
                    "{}\n{}",
                    crate::format::stamp(now),
                    crate::format::table(&readings, now)
                )
            };
            text.pop();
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

/// `maxtokens login <provider>`: reads the key from stdin (hidden when the
/// terminal supports it) and stores it; enables the provider in the config.
pub fn login(provider: Provider, config_path: Option<&Path>) -> i32 {
    let (mut config, path) = match load_config(config_path) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    let key = match read_key(provider) {
        Ok(k) => k,
        Err(e) => return fail(&e),
    };
    let key = match clean_key(&key) {
        Ok(k) => k.to_string(),
        Err(e) => return fail(&e),
    };
    if let Err(e) = KeyringStore.set(provider.id(), &key) {
        return fail(&e);
    }
    let changed = config.ensure_provider(provider);
    if changed {
        if let Err(e) = config.save(&path) {
            eprintln!(
                "maxtokens: key stored, but writing {} failed: {e}",
                path.display()
            );
            return EXIT_PROVIDER_FAILED;
        }
    }
    println!(
        "Key for {} stored in the OS credential store (service \"maxtokens\").\n{}",
        provider.id(),
        if changed {
            format!(
                "Provider `{}` enabled in {}.",
                provider.id(),
                path.display()
            )
        } else {
            format!("Config unchanged ({}).", path.display())
        }
    );
    println!("Try: maxtokens --json");
    EXIT_OK
}

fn read_key(provider: Provider) -> Result<String, Error> {
    let hint = format!(
        "{} — get one from {}",
        provider.display_name(),
        provider.key_source()
    );
    if std::io::stdin().is_terminal() {
        eprintln!("Paste the API key for {hint}, then press Enter (input hidden):");
        rpassword::read_password().map_err(|e| Error::Other(format!("reading the key: {e}")))
    } else {
        eprintln!("Reading the API key for {hint} from stdin…");
        let mut line = String::new();
        std::io::stdin()
            .read_to_string(&mut line)
            .map_err(|e| Error::io("reading stdin", e))?;
        // Piped input may carry a trailing newline (or several lines: take the first non-empty).
        Ok(line
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .to_string())
    }
}

/// `maxtokens logout <provider>`: deletes the key and disables the provider.
pub fn logout(provider: Provider, config_path: Option<&Path>) -> i32 {
    let (mut config, path) = match load_config(config_path) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    match KeyringStore.delete(provider.id()) {
        Ok(true) => println!(
            "Key for {} removed from the OS credential store.",
            provider.id()
        ),
        Ok(false) => println!("No key stored for {}.", provider.id()),
        Err(e) => return fail(&e),
    }
    if config.remove_provider(provider) {
        if let Err(e) = config.save(&path) {
            return fail(&e);
        }
        println!(
            "Provider `{}` removed from {}.",
            provider.id(),
            path.display()
        );
    }
    EXIT_OK
}

fn pad(s: &str, width: usize) -> String {
    format!("{s:<width$}")
}

fn header(id: &str, name: &str, key: &str, enabled: &str) -> String {
    format!(
        "{}{}{}{}",
        pad(id, 12),
        pad(name, 26),
        pad(key, 10),
        pad(enabled, 9)
    )
}

/// `maxtokens providers`: the catalog with key status.
pub fn providers(config_path: Option<&Path>) -> i32 {
    let (config, path) = match load_config(config_path) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    println!("Config: {}", path.display());
    println!("{}INTERVAL", header("ID", "NAME", "KEY", "ENABLED"));
    let mut store_error: Option<Error> = None;
    for provider in Provider::ALL {
        let key = match KeyringStore.get(provider.id()) {
            Ok(Some(_)) => "stored",
            Ok(None) => "missing",
            Err(e) => {
                store_error.get_or_insert(e);
                "unknown"
            }
        };
        println!(
            "{}{}{}{}{}s",
            pad(provider.id(), 12),
            pad(provider.display_name(), 26),
            pad(key, 10),
            pad(
                if config.is_configured(provider) {
                    "yes"
                } else {
                    "no"
                },
                9
            ),
            config.interval_for(provider).as_secs()
        );
    }
    if let Some(e) = store_error {
        eprintln!("\n{e}");
        eprintln!(
            "Windows Credential Manager and macOS Keychain work out of the box; on Linux a running \
             Secret Service (GNOME Keyring / KWallet over D-Bus) is required — usually not available in WSL."
        );
        return EXIT_PROVIDER_FAILED;
    }
    println!(
        "\nDefault interval: {}s (minimum {}s). Enable a provider with `maxtokens login <id>`.",
        config.interval_secs.unwrap_or(DEFAULT_INTERVAL_SECS),
        usage_core::model::MIN_INTERVAL_SECS
    );
    EXIT_OK
}
