use std::env;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

const TEST_SECRET: &str = "super-secret-pw-99";

const WEB_FLOW_SCRIPT: &str = r#"
USER = "admin"
PASS = secret_env("API_PASSWORD")
BASE = env("BASE_URL")
TARGET = env("TARGET")
PORT = env("PORT")

target(
    TARGET,
    args = ["--port", PORT],
    env = {"EXPECTED_PASSWORD": PASS},
    backend = "lldb",
    timeout = "15s",
)

breakpoint(function = "web_server::verify_login")

run()
wait_http(BASE + "/health")

login = curl(["-X", "POST", BASE + "/login", "-u", USER + ":" + PASS])

stop = wait_break()
show("username")
print("stopped in", stop.function)
resume()

resp = login.wait()
expect(resp.status == 200, "login should succeed")
expect("token" in resp.body, "response should include token")
print("login ok:", resp.status)
"#;

fn ensure_web_server_fixture_built() -> PathBuf {
    let binary = Path::new("tests/fixtures/web_server/target/debug/web_server");
    if !binary.is_file() {
        let status = Command::new("cargo")
            .args([
                "build",
                "--manifest-path",
                "tests/fixtures/web_server/Cargo.toml",
            ])
            .status()
            .expect("failed to invoke cargo build for web_server fixture");
        assert!(
            status.success(),
            "building tests/fixtures/web_server failed with status {status:?}"
        );
    }
    binary
        .canonicalize()
        .expect("web_server binary path should resolve")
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

fn temp_script_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    env::temp_dir().join(format!("dbac_{label}_{}_{nanos}.dbac", process::id()))
}

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn run_web_flow(label: &str, backend: &str, verbose: bool) -> (process::Output, String, String) {
    let binary = ensure_web_server_fixture_built();
    let port = free_ephemeral_port();
    let base_url = format!("http://127.0.0.1:{port}");
    let script_path = temp_script_path(label);
    fs::write(&script_path, WEB_FLOW_SCRIPT).expect("failed to write temp web script");

    let mut cmd = dbac_cmd();
    if verbose {
        cmd.arg("--verbose");
    }
    cmd.args(["--backend", backend]);
    let output = cmd
        .arg(&script_path)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .env("API_PASSWORD", TEST_SECRET)
        .env("BASE_URL", &base_url)
        .env("TARGET", &binary)
        .env("PORT", port.to_string())
        .output()
        .expect("failed to execute dbac against web_server fixture");

    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (output, stdout, stderr)
}

fn assert_web_flow_succeeded(output: &process::Output, stdout: &str, stderr: &str, verbose: bool) {
    assert!(
        output.status.success(),
        "dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );

    assert!(
        stdout.contains("username = \"admin\""),
        "expected username local in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("verify_login"),
        "expected verify_login stop in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("login ok: 200"),
        "expected login response status 200 in stdout:\n{stdout}"
    );
    if verbose {
        assert!(
            stderr.contains("[dap]") && stderr.contains("initialize"),
            "expected verbose DAP traffic in stderr:\n{stderr}"
        );
    }
    assert!(
        !stdout.contains(TEST_SECRET),
        "secret leaked in stdout:\n{stdout}"
    );
    assert!(
        !stderr.contains(TEST_SECRET),
        "secret leaked in stderr:\n{stderr}"
    );
}

#[test]
fn web_server_background_curl_breakpoint_and_secret_redaction() {
    let (output, stdout, stderr) = run_web_flow("web_flow_lldb", "lldb", false);
    assert_web_flow_succeeded(&output, &stdout, &stderr, false);
}

#[test]
fn web_server_verbose_does_not_leak_secret_in_stdout_or_stderr() {
    let (output, stdout, stderr) = run_web_flow("web_flow_lldb_verbose", "lldb", true);
    assert_web_flow_succeeded(&output, &stdout, &stderr, true);
}

#[test]
fn web_server_gdb_background_curl_breakpoint_and_secret_redaction() {
    let (output, stdout, stderr) = run_web_flow("web_flow_gdb", "gdb", false);
    assert_web_flow_succeeded(&output, &stdout, &stderr, false);
}

#[test]
fn web_server_gdb_verbose_does_not_leak_secret_in_stdout_or_stderr() {
    let (output, stdout, stderr) = run_web_flow("web_flow_gdb_verbose", "gdb", true);
    assert_web_flow_succeeded(&output, &stdout, &stderr, true);
}

#[test]
fn live_expect_failure_exits_one_with_location() {
    let script_path = temp_script_path("expect_fail");
    let script = "run_flag = True\nexpect(False, \"status check failed\")\n";
    fs::write(&script_path, script).expect("failed to write temp expect script");

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to execute dbac on failing expect script");

    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(1),
        "failed expect() should exit 1, got {:?}, stderr:\n{stderr}",
        output.status
    );
    assert!(
        stderr.contains("status check failed") && stderr.contains(":2"),
        "stderr should include expect message and line 2, got:\n{stderr}"
    );
}
