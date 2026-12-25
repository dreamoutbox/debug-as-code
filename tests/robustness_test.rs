use std::env;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde_json::Value;

const TEST_SECRET: &str = "ultra-secret-phase8-token";

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn temp_script_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    env::temp_dir().join(format!(
        "dbac_robust_{label}_{}_{nanos}.dbac",
        process::id()
    ))
}

fn ensure_fixture_built(name: &str) -> PathBuf {
    let binary = Path::new("examples")
        .join(name)
        .join("target/debug")
        .join(name);
    if !binary.is_file() {
        let manifest = format!("examples/{name}/Cargo.toml");
        let status = Command::new("cargo")
            .args(["build", "--manifest-path", &manifest])
            .status()
            .unwrap_or_else(|err| panic!("failed to build example {name}: {err}"));
        assert!(
            status.success(),
            "building {manifest} failed with status {status:?}"
        );
    }
    binary
        .canonicalize()
        .unwrap_or_else(|err| panic!("example binary {name} should resolve: {err}"))
}

fn free_ephemeral_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("failed to bind ephemeral port");
    let port = listener
        .local_addr()
        .expect("listener should have local addr")
        .port();
    drop(listener);
    port
}

fn parse_ndjson(stdout: &str) -> Vec<Value> {
    let lines: Vec<&str> = stdout.lines().filter(|line| !line.is_empty()).collect();
    assert!(!lines.is_empty(), "expected non-empty NDJSON output");
    lines
        .into_iter()
        .map(|line| {
            serde_json::from_str(line)
                .unwrap_or_else(|err| panic!("invalid JSON line '{line}': {err}"))
        })
        .collect()
}

#[test]
fn wait_http_timeout_exits_two_promptly() {
    let port = free_ephemeral_port();
    let script_path = temp_script_path("wait_http_timeout");
    let script = format!("wait_http(\"http://127.0.0.1:{port}/health\", timeout_ms = 1000)\n");
    fs::write(&script_path, script).expect("failed to write timeout script");

    let start = Instant::now();
    let output = dbac_cmd()
        .arg(&script_path)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .output()
        .expect("failed to execute dbac");
    let elapsed = start.elapsed();
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(2),
        "wait_http timeout should exit 2, got {:?}, stderr:\n{stderr}",
        output.status
    );
    assert!(
        stderr.to_lowercase().contains("timed out"),
        "stderr should mention timeout, got:\n{stderr}"
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "wait_http timeout took too long: {elapsed:?}"
    );
}

#[test]
fn wait_break_timeout_on_running_server_exits_two_promptly() {
    let binary = ensure_fixture_built("web_server");
    let port = free_ephemeral_port();
    let script_path = temp_script_path("wait_break_timeout");
    let script = format!(
        r#"
target({program:?}, args = ["--port", "{port}"], backend = "lldb", timeout_ms = 1000)
breakpoint(function = "nonexistent_never_hit_fn")
start()
wait_http("http://127.0.0.1:{port}/health", timeout_ms = 5000)
wait_break(timeout_ms = 1000)
"#,
        program = binary.to_string_lossy(),
    );
    fs::write(&script_path, script).expect("failed to write break timeout script");

    let start = Instant::now();
    let output = dbac_cmd()
        .arg(&script_path)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .output()
        .expect("failed to execute dbac");
    let elapsed = start.elapsed();
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(2),
        "wait_break timeout should exit 2, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stderr.to_lowercase().contains("timed out"),
        "stderr should mention timeout, got:\n{stderr}"
    );
    assert!(
        elapsed < Duration::from_secs(12),
        "wait_break timeout took too long: {elapsed:?}"
    );
}

#[test]
fn expect_failure_while_stopped_dumps_stack_and_locals_and_exits_one() {
    let binary = ensure_fixture_built("cli_simple");
    let main_rs = Path::new("examples/cli_simple/src/main.rs")
        .canonicalize()
        .expect("cli_simple main.rs path should resolve");
    let script_path = temp_script_path("expect_stopped");
    let script = format!(
        r#"target({program:?}, backend = "lldb", timeout_ms = 15000)
breakpoint("{main_rs}:27")
start()
wait_break()
expect(False, "boom")
"#,
        program = binary.to_string_lossy(),
        main_rs = main_rs.to_string_lossy(),
    );
    fs::write(&script_path, script).expect("failed to write expect script");

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to execute dbac");
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(1),
        "expect failure should exit 1, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stderr.contains("boom") && stderr.contains(":5"),
        "stderr should include 'boom' and script line 5, got:\n{stderr}"
    );
    assert!(
        stdout.contains("+++ STACK:") && stdout.contains("verify_user"),
        "expected +++ STACK: trace dump in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("+++ LOCALS:") && stdout.contains("token"),
        "expected +++ LOCALS: dump in stdout:\n{stdout}"
    );
}

#[test]
fn debuggee_early_exit_before_breakpoint_exits_two() {
    let binary = ensure_fixture_built("cli_simple");
    for backend in ["lldb", "gdb"] {
        let script_path = temp_script_path(&format!("early_exit_{backend}"));
        let script = format!(
            r#"target({program:?}, backend = "{backend}", timeout_ms = 10000)
breakpoint(function = "nonexistent_never_hit")
start()
wait_break()
"#,
            program = binary.to_string_lossy(),
        );
        fs::write(&script_path, script).expect("failed to write early exit script");

        let output = dbac_cmd()
            .arg(&script_path)
            .output()
            .expect("failed to execute dbac");
        let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(2),
            "backend {backend}: early exit should exit 2, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        let lower = stderr.to_lowercase();
        assert!(
            lower.contains("exited") || lower.contains("terminated"),
            "backend {backend}: stderr should mention exit/termination, got:\n{stderr}"
        );
    }
}

#[test]
fn json_format_runs_simple_fixture_with_expected_schema() {
    ensure_fixture_built("cli_simple");

    let output = dbac_cmd()
        .args([
            "--format",
            "json",
            "examples/cli_simple/dbacs/cli_simple.dbac",
        ])
        .output()
        .expect("failed to execute dbac --format json");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac --format json exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );

    let events = parse_ndjson(&stdout);
    let event_names: Vec<&str> = events
        .iter()
        .map(|item| {
            item.get("event")
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("missing string 'event' field in {item}"))
        })
        .collect();

    for expected in [
        "stop",
        "show",
        "locals",
        "step",
        "return_value",
        "resume",
        "print",
    ] {
        assert!(
            event_names.contains(&expected),
            "expected event '{expected}' in {event_names:?}"
        );
    }

    assert!(
        events.iter().any(|item| {
            item.get("event").and_then(Value::as_str) == Some("stop")
                && item
                    .get("function")
                    .and_then(Value::as_str)
                    .is_some_and(|f| f.contains("verify_user"))
                && item.get("line").and_then(Value::as_u64) == Some(27)
        }),
        "expected structured stop event for verify_user:27 in {events:?}"
    );
}

#[test]
fn json_format_redacts_secrets_in_live_web_flow() {
    let binary = ensure_fixture_built("web_server");
    let port = free_ephemeral_port();
    let base_url = format!("http://127.0.0.1:{port}");
    let script_path = temp_script_path("json_secret");
    let script = format!(
        r#"
PASS = secret_env("API_PASSWORD")
target({program:?}, args = ["--port", "{port}"], env = {{"EXPECTED_PASSWORD": PASS}}, backend = "lldb", timeout_ms = 15000)
breakpoint(function = "web_server::verify_login")
start()
wait_http("{base_url}/health")
req = curl(url = "{base_url}/login", method = "POST", auth = "admin:" + PASS)
hit = wait_break()
show("username")
print("using", PASS)
resume()
resp = req.wait()
expect(resp.status == 200, "login ok")
"#,
        program = binary.to_string_lossy(),
    );
    fs::write(&script_path, script).expect("failed to write json secret script");

    let output = dbac_cmd()
        .args(["--format", "json"])
        .arg(&script_path)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .env("API_PASSWORD", TEST_SECRET)
        .output()
        .expect("failed to execute dbac --format json");
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac --format json exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        !stdout.contains(TEST_SECRET),
        "secret leaked in JSON stdout:\n{stdout}"
    );
    assert!(
        !stderr.contains(TEST_SECRET),
        "secret leaked in stderr:\n{stderr}"
    );

    let events = parse_ndjson(&stdout);
    assert!(
        events.iter().any(|item| {
            item.get("event").and_then(Value::as_str) == Some("print")
                && item
                    .get("text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| text.contains("****"))
        }),
        "expected redacted print event in {events:?}"
    );
}

#[test]
fn check_mode_json_format_emits_redacted_actions() {
    let script_path = temp_script_path("check_json");
    let script = r#"
PASS = secret_env("API_PASSWORD")
target("./app", timeout_ms = 5000)
curl(url = "http://127.0.0.1:8080/login", auth = "admin:" + PASS)
start()
"#;
    fs::write(&script_path, script).expect("failed to write check json script");

    let output = dbac_cmd()
        .args(["--check", "--format", "json"])
        .arg(&script_path)
        .env("API_PASSWORD", TEST_SECRET)
        .output()
        .expect("failed to execute dbac --check --format json");
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac --check --format json exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        !stdout.contains(TEST_SECRET),
        "secret leaked in --check JSON stdout:\n{stdout}"
    );

    let events = parse_ndjson(&stdout);
    assert!(
        events
            .iter()
            .all(|item| item.get("event").and_then(Value::as_str) == Some("action")),
        "expected all --check JSON events to have event='action', got {events:?}"
    );
    assert!(
        events.iter().any(|item| {
            item.get("action")
                .and_then(Value::as_str)
                .is_some_and(|action| action.contains("****"))
        }),
        "expected redacted secret in --check JSON actions, got {events:?}"
    );
}
