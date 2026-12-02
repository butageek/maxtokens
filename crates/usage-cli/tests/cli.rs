//! End-to-end runs of the `maxtokens-cli` binary with every key variable
//! removed from the child's environment: nothing here touches the network.

use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_maxtokens-cli");
const KEY_VARS: [&str; 3] = ["OPENCODE_GO_API_KEY", "ZAI_API_KEY", "ZAI_API_BASE"];

fn run(args: &[&str]) -> Output {
    let mut cmd = Command::new(BIN);
    for var in KEY_VARS {
        cmd.env_remove(var);
    }
    cmd.args(args).output().expect("binary runs")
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
        "OPENCODE_GO_API_KEY",
        "ZAI_API_KEY",
        "ZAI_API_BASE",
        "--json",
        "--watch",
        "--interval",
        "--provider",
        "setx",
    ] {
        assert!(text.contains(needle), "help must mention {needle}:\n{text}");
    }
}

#[test]
fn version_matches_the_workspace() {
    let out = run(&["--version"]);
    assert!(out.status.success());
    assert!(
        stdout(&out).starts_with("maxtokens-cli "),
        "{}",
        stdout(&out)
    );
}

#[test]
fn no_keys_exits_2_and_names_the_variables() {
    for args in [vec!["--json"], vec![], vec!["--watch"]] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            stdout(&out).is_empty(),
            "nothing on stdout: {:?}",
            stdout(&out)
        );
        let err = stderr(&out);
        for var in KEY_VARS.iter().filter(|v| **v != "ZAI_API_BASE") {
            assert!(err.contains(var), "{var} missing from:\n{err}");
        }
        assert!(!err.contains("ZAI_CN"), "the China site is gone:\n{err}");
    }
}

#[test]
fn explicit_provider_without_key_is_a_json_error_with_the_hint() {
    let out = run(&["--json", "--provider", "zai"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    let readings: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad JSON ({e}): {text}"));
    assert_eq!(readings.as_array().unwrap().len(), 1);
    let u = &readings[0];
    assert_eq!(u["provider"], "zai");
    assert_eq!(u["windows"], serde_json::json!([]));
    assert!(u["fetched_at"].is_null());
    let err = u["error"].as_str().unwrap();
    assert!(
        err.contains("Set the ZAI_API_KEY environment variable"),
        "{err}"
    );

    let out = run(&["--json", "--provider", "zai", "--provider", "opencode-go"]);
    let readings: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(readings.as_array().unwrap().len(), 2);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn table_mode_shows_errors_below_the_table() {
    let out = run(&["--provider", "opencode-go"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(text.starts_with("MaxTokens — "), "{text}");
    assert!(
        text.contains("Errors:") && text.contains("OPENCODE_GO_API_KEY"),
        "{text}"
    );

    // The retired China-site id is a usage error, never a silent alias.
    let out = run(&["--provider", "zai-cn"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("invalid value 'zai-cn'"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn bad_input_is_a_usage_error() {
    let out = run(&["--provider", "cursor", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(
        err.contains("invalid value 'cursor'") && err.contains("possible values"),
        "{err}"
    );

    for secs in ["1", "9"] {
        let out = run(&["--watch", "--interval", secs]);
        assert_eq!(out.status.code(), Some(2), "--interval {secs}");
        assert!(stderr(&out).contains("interval"), "{:?}", stderr(&out));
    }
}
