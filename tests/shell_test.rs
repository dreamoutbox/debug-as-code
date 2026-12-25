use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde_json::Value;

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before unix epoch")
            .as_nanos();
        let path = env::temp_dir().join(format!("dbac_shell_{label}_{}_{nanos}", process::id()));
        fs::create_dir_all(&path).expect("failed to create temp dir");
        Self { path }
    }

    fn write_script(&self, name: &str, contents: &str) -> PathBuf {
        let script_path = self.path.join(name);
        fs::write(&script_path, contents).expect("failed to write temp script");
        script_path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path); // Best-effort cleanup of temporary test directory.
    }
}

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

#[test]
fn shell_captures_stdout_stderr_exit_code_and_duration() {
    let dir = TempDirGuard::new("capture");
    let script_path = dir.write_script(
        "capture.dbac",
        r#"
res = shell("printf 'hello-out\n'; printf 'warn-err\n' >&2")
expect(res.exit_code == 0, "expected exit code 0")
expect("hello-out" in res.stdout, "stdout missing marker")
expect("warn-err" in res.stderr, "stderr missing marker")
expect(res.duration_ms >= 0, "duration_ms should be non-negative")
print("OUT:" + res.stdout.strip())
print("ERR:" + res.stderr.strip())
"#,
    );

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to run dbac");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("+++ SHELL "),
        "missing SHELL log line:\n{stdout}"
    );
    assert!(
        stdout.contains("+++ SHELL exit=0 duration_ms="),
        "missing SHELL result line:\n{stdout}"
    );
    assert!(stdout.contains("OUT:hello-out"), "got:\n{stdout}");
    assert!(stdout.contains("ERR:warn-err"), "got:\n{stdout}");
}

#[test]
fn shell_resolves_relative_cwd_against_script_dir() {
    let dir = TempDirGuard::new("cwd");
    let subdir = dir.path.join("nested_work");
    fs::create_dir_all(&subdir).expect("failed to create subdir");
    let expected_cwd = subdir
        .canonicalize()
        .expect("failed to canonicalize subdir")
        .display()
        .to_string();

    let script_path = dir.write_script(
        "cwd.dbac",
        r#"
res = shell("pwd", cwd = "nested_work")
print("CWD:" + res.stdout.strip())
"#,
    );

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to run dbac");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!("CWD:{expected_cwd}")),
        "expected cwd {expected_cwd}, got:\n{stdout}"
    );
}

#[test]
fn shell_passes_custom_env() {
    let dir = TempDirGuard::new("env");
    let script_path = dir.write_script(
        "env.dbac",
        r#"
res = shell("printf '%s' \"$CUSTOM_GREETING\"", env = {"CUSTOM_GREETING": "hi-from-dbac"})
expect(res.stdout == "hi-from-dbac", "env var missing in shell")
print("ENV:" + res.stdout)
"#,
    );

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to run dbac");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("ENV:hi-from-dbac"), "got:\n{stdout}");
}

#[test]
fn shell_check_true_exits_one_with_script_line() {
    let dir = TempDirGuard::new("check_true");
    let script_path = dir.write_script(
        "fail.dbac",
        "shell(\"true\")\nshell(\"printf 'boom-msg\\n' >&2; exit 7\")\n",
    );

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to run dbac");

    assert_eq!(
        output.status.code(),
        Some(1),
        "check=True non-zero exit should return exit code 1, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("fail.dbac:2"),
        "stderr should report script line 2, got:\n{stderr}"
    );
    assert!(
        stderr.contains("7") && stderr.contains("boom-msg"),
        "stderr should include exit code and command stderr, got:\n{stderr}"
    );
}

#[test]
fn shell_check_false_returns_nonzero_exit_code_without_failing() {
    let dir = TempDirGuard::new("check_false");
    let script_path = dir.write_script(
        "allow_fail.dbac",
        r#"
res = shell("printf 'nonfatal-err\n' >&2; exit 9", check = False)
expect(res.exit_code == 9, "expected exit code 9")
expect("nonfatal-err" in res.stderr, "expected stderr text")
print("EXIT:" + str(res.exit_code))
"#,
    );

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to run dbac");

    assert!(
        output.status.success(),
        "check=False should not fail script, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("EXIT:9"), "got:\n{stdout}");
}

#[test]
fn shell_timeout_exits_two() {
    let dir = TempDirGuard::new("timeout");
    let script_path = dir.write_script("timeout.dbac", "shell(\"sleep 5\", timeout_ms = 100)\n");

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to run dbac");

    assert_eq!(
        output.status.code(),
        Some(2),
        "shell timeout should exit with infra code 2, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("timed out"),
        "stderr should mention timeout, got:\n{stderr}"
    );
}

#[test]
fn shell_json_format_emits_shell_event() {
    let dir = TempDirGuard::new("json");
    let script_path = dir.write_script(
        "json.dbac",
        r#"
res = shell("printf 'json-out'")
expect(res.exit_code == 0, "expected exit 0")
"#,
    );

    let output = dbac_cmd()
        .args(["--format", "json"])
        .arg(&script_path)
        .output()
        .expect("failed to run dbac --format json");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let events: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line must be valid JSON"))
        .collect();

    let shell_event = events
        .iter()
        .find(|event| event.get("event") == Some(&Value::String("shell".to_owned())))
        .expect("JSON output must include a 'shell' event");

    assert_eq!(
        shell_event.get("command").and_then(Value::as_str),
        Some("printf 'json-out'")
    );
    assert_eq!(
        shell_event.get("exit_code").and_then(Value::as_i64),
        Some(0)
    );
    assert!(
        shell_event
            .get("duration_ms")
            .and_then(Value::as_u64)
            .is_some(),
        "shell event should include numeric duration_ms: {shell_event}"
    );
}

#[test]
fn shell_redacts_secret_env_in_stdout_stderr_and_json() {
    let secret = "ultra-secret-shell-token-98765";
    let dir = TempDirGuard::new("secret");

    let ok_script = dir.write_script(
        "secret_ok.dbac",
        r#"
TOKEN = secret_env("SHELL_SECRET")
res = shell("printf 'out:%s\n' '" + TOKEN + "'; printf 'err:%s\n' '" + TOKEN + "' >&2")
print("P_OUT:" + res.stdout.strip())
print("P_ERR:" + res.stderr.strip())
"#,
    );

    let text_output = dbac_cmd()
        .arg(&ok_script)
        .env("SHELL_SECRET", secret)
        .output()
        .expect("failed to run dbac text secret test");
    assert!(
        text_output.status.success(),
        "expected exit 0, got {:?}, stderr: {}",
        text_output.status,
        String::from_utf8_lossy(&text_output.stderr)
    );
    let text_stdout = String::from_utf8_lossy(&text_output.stdout);
    let text_stderr = String::from_utf8_lossy(&text_output.stderr);
    assert!(
        !text_stdout.contains(secret) && !text_stderr.contains(secret),
        "secret leaked in text output:\nstdout={text_stdout}\nstderr={text_stderr}"
    );
    assert!(
        text_stdout.contains("P_OUT:out:****") && text_stdout.contains("P_ERR:err:****"),
        "expected masked secret in printed output, got:\n{text_stdout}"
    );

    let json_output = dbac_cmd()
        .args(["--format", "json"])
        .arg(&ok_script)
        .env("SHELL_SECRET", secret)
        .output()
        .expect("failed to run dbac json secret test");
    assert!(
        json_output.status.success(),
        "expected exit 0, got {:?}, stderr: {}",
        json_output.status,
        String::from_utf8_lossy(&json_output.stderr)
    );
    let json_stdout = String::from_utf8_lossy(&json_output.stdout);
    assert!(
        !json_stdout.contains(secret),
        "secret leaked in JSON output:\n{json_stdout}"
    );
    assert!(
        json_stdout.contains("****"),
        "expected redacted placeholder in JSON output:\n{json_stdout}"
    );

    let fail_script = dir.write_script(
        "secret_fail.dbac",
        r#"
TOKEN = secret_env("SHELL_SECRET")
shell("printf 'err:%s\n' '" + TOKEN + "' >&2; exit 3")
"#,
    );
    let fail_output = dbac_cmd()
        .arg(&fail_script)
        .env("SHELL_SECRET", secret)
        .output()
        .expect("failed to run dbac failing secret test");
    assert_eq!(fail_output.status.code(), Some(1));
    let fail_stdout = String::from_utf8_lossy(&fail_output.stdout);
    let fail_stderr = String::from_utf8_lossy(&fail_output.stderr);
    assert!(
        !fail_stdout.contains(secret) && !fail_stderr.contains(secret),
        "secret leaked on checked failure:\nstdout={fail_stdout}\nstderr={fail_stderr}"
    );
    assert!(
        fail_stderr.contains("err:****"),
        "expected redacted secret in checked failure stderr, got:\n{fail_stderr}"
    );
}
