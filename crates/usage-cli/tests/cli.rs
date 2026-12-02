//! End-to-end runs of the `maxtokens` binary. Nothing here touches the
//! network or needs a credential store: the cases either stop before a key is
//! needed or assert only on the shape of a failure.

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_maxtokens");

/// A config path that does not exist → "nothing configured".
fn no_config() -> PathBuf {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("config.toml");
    std::mem::forget(dir); // keep the (empty) dir alive for the test's duration
    path
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().expect("binary runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn help_explains_the_keys_and_the_flags() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let text = stdout(&out);
    for needle in [
        "maxtokens login <provider>",
        "--json",
        "--watch",
        "--interval",
        "--config",
        "opencode-go",
        "zai-cn",
    ] {
        assert!(text.contains(needle), "help must mention {needle}:\n{text}");
    }
    let out = run(&["login", "--help"]);
    assert!(out.status.success());
    assert!(stdout(&out).contains("PROVIDER"));
}

#[test]
fn version_matches_the_workspace() {
    let out = run(&["--version"]);
    assert!(out.status.success());
    assert!(stdout(&out).starts_with("maxtokens "), "{}", stdout(&out));
}

#[test]
fn nothing_configured_exits_2_with_the_login_hint() {
    let cfg = no_config();
    let cfg = cfg.to_str().unwrap();
    for args in [
        vec!["--json", "--config", cfg],
        vec!["--config", cfg],
        vec!["--watch", "--config", cfg],
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            stdout(&out).is_empty(),
            "nothing is printed on stdout: {:?}",
            stdout(&out)
        );
        let err = stderr(&out);
        assert!(
            err.contains("no providers configured") && err.contains("maxtokens login"),
            "{err}"
        );
    }
}

#[test]
fn unknown_provider_flag_is_a_usage_error() {
    let out = run(&["--provider", "cursor", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(
        err.contains("invalid value 'cursor'") && err.contains("possible values"),
        "{err}"
    );

    let out = run(&["login", "cursor"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("invalid value"), "{:?}", stderr(&out));
}

#[test]
fn interval_below_minimum_is_rejected() {
    let out = run(&["--watch", "--interval", "1"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("interval"), "{:?}", stderr(&out));
}

#[test]
fn explicit_provider_without_a_key_reports_json_error_no_network() {
    let cfg = no_config();
    let out = run(&[
        "--json",
        "--provider",
        "zai",
        "--config",
        cfg.to_str().unwrap(),
    ]);
    // With no key stored the provider slot fails with the login hint (exit 1);
    // on a machine without any credential store the store itself fails (exit 2).
    let code = out.status.code().unwrap();
    let text = stdout(&out);
    match code {
        1 => {
            let readings: serde_json::Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad JSON ({e}): {text}"));
            let u = &readings[0];
            assert_eq!(u["provider"], "zai");
            assert_eq!(u["windows"], serde_json::json!([]));
            assert!(u["fetched_at"].is_null());
            let err = u["error"].as_str().unwrap();
            assert!(err.contains("maxtokens login zai"), "{err}");
        }
        2 => {
            assert!(text.is_empty());
            assert!(
                stderr(&out).contains("credential store"),
                "{:?}",
                stderr(&out)
            );
        }
        other => panic!("unexpected exit code {other}: {}{}", text, stderr(&out)),
    }
}

#[test]
fn providers_lists_the_catalog() {
    let cfg = no_config();
    let out = run(&["providers", "--config", cfg.to_str().unwrap()]);
    let text = stdout(&out);
    for id in ["opencode-go", "zai", "zai-cn"] {
        assert!(text.contains(id), "{id} missing from:\n{text}");
    }
    assert!(text.contains("Config:"), "{text}");
    // Exit 0 when the store answers, 1 when it is unavailable — both list the catalog.
    assert!(
        matches!(out.status.code(), Some(0) | Some(1)),
        "{:?}",
        out.status.code()
    );
}

#[test]
fn bad_config_file_is_reported_with_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "[[providers]]\nid = \"cursor\"\n").unwrap();
    let out = run(&["--json", "--config", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(
        err.contains("config file") && err.contains("unknown provider `cursor`"),
        "{err}"
    );
}
