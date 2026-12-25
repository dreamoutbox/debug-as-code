use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use dbac::dap::DapOptions;
use dbac::script::RecordedAction;
use dbac::script::eval_with_vars;
use dbac::vars::VarStore;

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn temp_script_path(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    env::temp_dir().join(format!("dbac_{label}_{}_{nanos}.dbac", process::id()))
}

#[test]
fn env_default_used_when_unset_in_live_mode() {
    let vars = VarStore::from_map(BTreeMap::new());
    let script = r#"
BASE = env("BASE_URL", default = "http://localhost:9090")
print(BASE)
"#;
    let output = eval_with_vars(Path::new("defaults.dbac"), script, vars, None)
        .expect("env with default should succeed");
    assert_eq!(output.printed, vec!["http://localhost:9090"]);
}

#[test]
fn missing_env_reports_variable_name_and_script_line() {
    let vars = VarStore::from_map(BTreeMap::new());
    let script = "start()\nTOKEN = env(\"API_TOKEN\")\n";
    let err = eval_with_vars(Path::new("missing_env.dbac"), script, vars, None)
        .expect_err("missing required env() should fail in live mode");
    let message = err.to_string();
    assert!(
        message.contains("API_TOKEN"),
        "error should name missing env var API_TOKEN, got:\n{message}"
    );
    assert!(
        message.contains("missing_env.dbac:2"),
        "error should report script line 2, got:\n{message}"
    );
}

#[test]
fn missing_secret_env_reports_variable_name_and_script_line() {
    let vars = VarStore::from_map(BTreeMap::new());
    let script = "start()\nstart()\nPASS = secret_env(\"API_PASSWORD\")\n";
    let err = eval_with_vars(Path::new("missing_secret.dbac"), script, vars, None)
        .expect_err("missing required secret_env() should fail in live mode");
    let message = err.to_string();
    assert!(
        message.contains("API_PASSWORD"),
        "error should name missing secret var API_PASSWORD, got:\n{message}"
    );
    assert!(
        message.contains("missing_secret.dbac:3"),
        "error should report script line 3, got:\n{message}"
    );
}

#[test]
fn print_masks_secret_and_concatenated_strings() {
    let vars = VarStore::from_map(BTreeMap::from([(
        "API_PASSWORD".to_owned(),
        "hunter2-pw".to_owned(),
    )]));
    let script = r#"
USER = "admin"
PASS = secret_env("API_PASSWORD")
print(PASS)
print(USER + ":" + PASS)
curl(url = "http://localhost:8080/login", auth = USER + ":" + PASS)
"#;
    let output = eval_with_vars(Path::new("mask.dbac"), script, vars, None)
        .expect("script with set secret should evaluate");

    assert_eq!(output.printed, vec!["****", "admin:****"]);
    for line in &output.printed {
        assert!(
            !line.contains("hunter2-pw"),
            "secret leaked in printed output: {line}"
        );
    }

    let saw_real_curl_arg = output.actions.iter().any(|action| match action {
        RecordedAction::Curl(req) => req.auth.as_deref() == Some("admin:hunter2-pw"),
        _ => false,
    });
    assert!(
        saw_real_curl_arg,
        "curl should receive the real secret value so downstream requests authenticate"
    );
}

#[test]
fn dap_options_redactor_masks_secrets_registered_later() {
    let vars = VarStore::from_map(BTreeMap::from([(
        "LATE_SECRET".to_owned(),
        "top-secret-token".to_owned(),
    )]));
    let options = DapOptions {
        redactor: Some(vars.redactor().as_dap_redactor()),
        ..DapOptions::default()
    };

    let script = r#"TOKEN = secret_env("LATE_SECRET")"#;
    eval_with_vars(Path::new("late.dbac"), script, vars, None)
        .expect("script registering LATE_SECRET should evaluate");

    let dap_redactor = options
        .redactor
        .as_ref()
        .expect("DapOptions redactor should be set");
    let frame = r#"{"command":"launch","arguments":{"env":{"TOKEN":"top-secret-token"}}}"#;
    let masked = dap_redactor(frame);
    assert!(
        !masked.contains("top-secret-token"),
        "DAP redactor leaked secret registered mid-script: {masked}"
    );
    assert_eq!(
        masked,
        r#"{"command":"launch","arguments":{"env":{"TOKEN":"****"}}}"#
    );
}

#[test]
fn cli_check_masks_secret_env_in_stdout_and_stderr() {
    let script_path = temp_script_path("check_secret");
    let script = r#"
PASS = secret_env("MY_SECRET")
print(PASS)
curl(url = "http://localhost:8080/login", auth = "admin:" + PASS)
"#;
    fs::write(&script_path, script).expect("failed to write temp script");

    let output = dbac_cmd()
        .arg("--check")
        .arg(&script_path)
        .env("MY_SECRET", "s3cr3t-pw")
        .output()
        .expect("failed to execute dbac --check");

    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    assert!(
        output.status.success(),
        "dbac --check should succeed, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stdout.contains("s3cr3t-pw"),
        "secret leaked to stdout:\n{stdout}"
    );
    assert!(
        !stderr.contains("s3cr3t-pw"),
        "secret leaked to stderr:\n{stderr}"
    );
    assert!(
        stdout.contains("admin:****"),
        "expected masked secret in curl output, got:\n{stdout}"
    );
}
