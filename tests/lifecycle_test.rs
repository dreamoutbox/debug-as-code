use std::env;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde_json::Value;

const TEST_SECRET: &str = "lifecycle-secret-token-55";

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn ensure_example_built(name: &str) -> PathBuf {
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
        .expect("listener should have local address")
        .port();
    drop(listener);
    port
}

fn temp_script_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    env::temp_dir().join(format!(
        "dbac_lifecycle_{label}_{}_{nanos}.dbac",
        process::id()
    ))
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
fn start_stop_restart_and_kill_web_server() {
    let binary = ensure_example_built("web_server");
    for backend in ["lldb", "gdb"] {
        let port = free_ephemeral_port();
        let base_url = format!("http://127.0.0.1:{port}");
        let script_path = temp_script_path(&format!("web_restart_{backend}"));
        let script = format!(
            r#"
PASS = secret_env("API_PASSWORD")
target({program:?}, args = ["--port", "{port}"], env = {{"EXPECTED_PASSWORD": PASS}}, backend = "{backend}", timeout_ms = 15000)
breakpoint(function = "web_server::verify_login")

start()
wait_http("{base_url}/health")
req1 = curl(url = "{base_url}/login", method = "POST", auth = "admin:" + PASS)
hit1 = wait_break()
show("username")
print("run1:", hit1.function)
resume()
resp1 = req1.wait()
expect(resp1.status == 200, "first login failed")
stop()

start()
wait_http("{base_url}/health")
req2 = curl(url = "{base_url}/login", method = "POST", auth = "admin:" + PASS)
hit2 = wait_break()
print("run2:", hit2.function)
resume()
resp2 = req2.wait()
expect(resp2.status == 200, "second login failed")
stop(kill = True)
"#,
            program = binary.to_string_lossy(),
        );
        fs::write(&script_path, script).expect("failed to write lifecycle web script");

        let output = dbac_cmd()
            .arg(&script_path)
            .env("NO_PROXY", "127.0.0.1,localhost")
            .env("no_proxy", "127.0.0.1,localhost")
            .env("API_PASSWORD", TEST_SECRET)
            .output()
            .expect("failed to execute dbac");
        let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "backend {backend}: expected success, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("run1:") && stdout.contains("run2:"),
            "backend {backend}: expected both runs in stdout:\n{stdout}"
        );
        assert!(
            stdout.contains("+++ STOP_TARGET graceful")
                && stdout.contains("+++ STOP_TARGET killed"),
            "backend {backend}: expected graceful and killed stop lines in stdout:\n{stdout}"
        );
        assert!(
            !stdout.contains(TEST_SECRET) && !stderr.contains(TEST_SECRET),
            "backend {backend}: secret leaked"
        );
    }
}

#[test]
fn stop_kill_while_stopped_at_breakpoint() {
    let binary = ensure_example_built("cli_simple");
    for backend in ["lldb", "gdb"] {
        let script_path = temp_script_path(&format!("kill_at_bp_{backend}"));
        let script = format!(
            r#"
target({program:?}, backend = "{backend}", timeout_ms = 15000)
breakpoint(function = "cli_simple::compute_score")
start()
hit = wait_break()
print("stopped:", hit.function)
stop(kill = True)
"#,
            program = binary.to_string_lossy(),
        );
        fs::write(&script_path, script).expect("failed to write kill-at-bp script");

        let output = dbac_cmd()
            .arg(&script_path)
            .output()
            .expect("failed to execute dbac");
        let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "backend {backend}: stop(kill=True) at breakpoint failed: {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("+++ STOP_TARGET killed"),
            "backend {backend}: expected +++ STOP_TARGET killed in stdout:\n{stdout}"
        );
    }
}

#[test]
fn stop_after_natural_exit_and_restart() {
    let binary = ensure_example_built("cli_simple");
    for backend in ["lldb", "gdb"] {
        let script_path = temp_script_path(&format!("after_exit_{backend}"));
        let script = format!(
            r#"
target({program:?}, backend = "{backend}", timeout_ms = 15000)
breakpoint(function = "cli_simple::compute_score")

start()
hit1 = wait_break()
print("hit1:", hit1.function)
resume()
sleep(250)
stop()

start()
hit2 = wait_break()
print("hit2:", hit2.function)
stop(kill = True)
"#,
            program = binary.to_string_lossy(),
        );
        fs::write(&script_path, script).expect("failed to write after-exit script");

        let output = dbac_cmd()
            .arg(&script_path)
            .output()
            .expect("failed to execute dbac");
        let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "backend {backend}: stop after exit + restart failed: {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("hit1:") && stdout.contains("hit2:"),
            "backend {backend}: expected both breakpoint hits in stdout:\n{stdout}"
        );
        assert!(
            stdout.contains("+++ STOP_TARGET graceful")
                && stdout.contains("+++ STOP_TARGET killed"),
            "backend {backend}: expected graceful and killed stop markers in stdout:\n{stdout}"
        );
    }
}

#[test]
fn stop_without_start_or_double_stop_exits_one() {
    let binary = ensure_example_built("cli_simple");

    let no_start_path = temp_script_path("stop_no_start");
    fs::write(&no_start_path, "stop()\n").expect("failed to write stop-without-start script");
    let no_start_out = dbac_cmd()
        .arg(&no_start_path)
        .output()
        .expect("failed to execute dbac");
    let _ = fs::remove_file(&no_start_path); // Best-effort cleanup of temporary test file.
    assert_eq!(
        no_start_out.status.code(),
        Some(1),
        "stop() before start() should exit 1, stderr:\n{}",
        String::from_utf8_lossy(&no_start_out.stderr)
    );

    let double_stop_path = temp_script_path("double_stop");
    let double_stop_script = format!(
        r#"
target({program:?}, backend = "lldb", timeout_ms = 15000)
breakpoint(function = "cli_simple::compute_score")
start()
wait_break()
stop(kill = True)
stop()
"#,
        program = binary.to_string_lossy(),
    );
    fs::write(&double_stop_path, double_stop_script).expect("failed to write double-stop script");
    let double_stop_out = dbac_cmd()
        .arg(&double_stop_path)
        .output()
        .expect("failed to execute dbac");
    let _ = fs::remove_file(&double_stop_path); // Best-effort cleanup of temporary test file.
    assert_eq!(
        double_stop_out.status.code(),
        Some(1),
        "second stop() should exit 1, stderr:\n{}",
        String::from_utf8_lossy(&double_stop_out.stderr)
    );
}

#[test]
fn json_format_emits_target_start_and_target_stop_events() {
    let binary = ensure_example_built("cli_simple");
    let script_path = temp_script_path("json_lifecycle");
    let script = format!(
        r#"
target({program:?}, backend = "lldb", timeout_ms = 15000)
breakpoint(function = "cli_simple::compute_score")
start()
wait_break()
stop()
start()
wait_break()
stop(kill = True)
"#,
        program = binary.to_string_lossy(),
    );
    fs::write(&script_path, script).expect("failed to write json lifecycle script");

    let output = dbac_cmd()
        .args(["--format", "json"])
        .arg(&script_path)
        .output()
        .expect("failed to execute dbac --format json");
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "json lifecycle script failed: {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );

    let events = parse_ndjson(&stdout);
    let start_count = events
        .iter()
        .filter(|ev| ev.get("event").and_then(Value::as_str) == Some("target_start"))
        .count();
    assert_eq!(
        start_count, 2,
        "expected 2 target_start events in {events:?}"
    );

    let stop_events: Vec<&Value> = events
        .iter()
        .filter(|ev| ev.get("event").and_then(Value::as_str) == Some("target_stop"))
        .collect();
    assert_eq!(
        stop_events.len(),
        2,
        "expected 2 target_stop events in {events:?}"
    );
    assert_eq!(stop_events[0]["killed"], serde_json::json!(false));
    assert_eq!(stop_events[0]["escalated"], serde_json::json!(false));
    assert_eq!(stop_events[1]["killed"], serde_json::json!(true));
    assert_eq!(stop_events[1]["escalated"], serde_json::json!(false));
}
