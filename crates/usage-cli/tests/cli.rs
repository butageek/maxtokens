//! End-to-end runs of the `maxtokens-cli` binary with every key variable
//! removed from the child's environment: nothing here touches the network.

use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_maxtokens-cli");
const KEY_VARS: [&str; 5] = [
    "OPENCODE_GO_API_KEY",
    "ZAI_API_KEY",
    "ZAI_API_BASE",
    "CODEX_API_BASE",
    "ANTIGRAVITY_HOME",
];

/// A Codex home that does not exist, so tests never read the developer's
/// real `~/.codex/auth.json`.
fn no_codex_home() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("maxtokens-cli-no-codex-{}", std::process::id()))
}

/// An Antigravity home that does not exist, so tests never read the
/// developer's real `~/.gemini` login.
fn no_antigravity_home() -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "maxtokens-cli-no-antigravity-{}",
        std::process::id()
    ))
}

fn run(args: &[&str]) -> Output {
    run_with_env(args, &[])
}

fn run_with_env(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(BIN);
    for var in KEY_VARS {
        cmd.env_remove(var);
    }
    cmd.env("CODEX_HOME", no_codex_home());
    cmd.env("ANTIGRAVITY_HOME", no_antigravity_home());
    for (name, value) in envs {
        cmd.env(name, value);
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
        "CODEX_HOME",
        "CODEX_API_BASE",
        "ANTIGRAVITY_HOME",
        "1.5.22",
        "codex",
        "antigravity",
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
        for var in ["OPENCODE_GO_API_KEY", "ZAI_API_KEY", "CODEX_HOME"] {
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
fn codex_without_a_login_is_a_json_error_with_the_fix() {
    // CODEX_HOME points at a nonexistent directory (see `run`): no Codex CLI
    // login, no network — exit 1 with the actionable message.
    let out = run(&["--json", "--provider", "codex"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    let readings: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad JSON ({e}): {text}"));
    assert_eq!(readings.as_array().unwrap().len(), 1);
    let u = &readings[0];
    assert_eq!(u["provider"], "codex");
    assert_eq!(u["windows"], serde_json::json!([]));
    assert!(u["fetched_at"].is_null());
    let err = u["error"].as_str().unwrap();
    assert!(err.contains("codex login"), "{err}");
    assert!(err.contains("CODEX_HOME"), "{err}");
    assert!(err.contains("auth.json"), "{err}");
}

#[test]
fn antigravity_without_a_login_is_a_json_error_with_the_fix() {
    let out = run(&["--json", "--provider", "antigravity"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    let readings: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad JSON ({e}): {text}"));
    assert_eq!(readings.as_array().unwrap().len(), 1);
    let u = &readings[0];
    assert_eq!(u["provider"], "antigravity");
    assert_eq!(u["windows"], serde_json::json!([]));
    let err = u["error"].as_str().unwrap();
    assert!(err.contains("no Antigravity CLI login found"), "{err}");
    assert!(err.contains("agy usage --json"), "{err}");
}

#[test]
fn codex_signed_in_with_an_api_key_explains_the_missing_quota() {
    // A synthetic CODEX_HOME whose auth.json holds only an API key: Codex
    // has no ChatGPT subscription quota to report, and nothing is sent.
    let dir =
        std::env::temp_dir().join(format!("maxtokens-cli-codex-apikey-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("auth.json"),
        r#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-synthetic"}"#,
    )
    .unwrap();
    let home = dir.to_string_lossy().into_owned();
    let out = run_with_env(&["--json", "--provider", "codex"], &[("CODEX_HOME", &home)]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    let readings: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("bad JSON ({e}): {text}"));
    let u = &readings.as_array().unwrap()[0];
    assert_eq!(u["provider"], "codex");
    assert_eq!(u["windows"], serde_json::json!([]));
    let err = u["error"].as_str().unwrap();
    assert!(err.contains("has no ChatGPT subscription quota"), "{err}");
    assert!(err.contains("codex login"), "{err}");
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

#[cfg(unix)]
#[test]
fn antigravity_uses_the_cli_even_without_token_files() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("maxtokens-agy-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join(".gemini")).unwrap();
    let agy = dir.join("official cli");
    fs::write(
        &agy,
        format!(
            r#"#!/bin/sh
[ "$#" = 2 ] && [ "$1" = usage ] && [ "$2" = --json ] || exit 1
[ -z "$OPENCODE_GO_API_KEY$ZAI_API_KEY" ] || exit 2
echo private-diagnostic >&2
printf '%s' '{}'
"#,
            include_str!("../../usage-core/fixtures/antigravity_quota.json")
        ),
    )
    .unwrap();
    fs::set_permissions(&agy, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cli = Command::new(BIN);
    cli.env_clear()
        .env("HOME", &dir)
        .env("ANTIGRAVITY_CLI_PATH", &agy)
        .arg("--json");
    let out = cli.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let readings: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(readings[0]["provider"], "antigravity");
    assert_eq!(readings[0]["windows"].as_array().unwrap().len(), 4);
    assert!(!stderr(&out).contains("private-diagnostic"));

    cli.args(["--provider", "antigravity"])
        .env("OPENCODE_GO_API_KEY", "synthetic")
        .env("ZAI_API_KEY", "synthetic");
    assert!(cli.output().unwrap().status.success());
    fs::write(&agy, "#!/bin/sh\necho private-diagnostic\nexit 9\n").unwrap();
    let failure = cli.output().unwrap();
    assert_eq!(failure.status.code(), Some(1));
    assert!(stdout(&failure).contains("exit 9"));
    assert!(!stdout(&failure).contains("private-diagnostic"));
    fs::remove_dir_all(dir).unwrap();
}
