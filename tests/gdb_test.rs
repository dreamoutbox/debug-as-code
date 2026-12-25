use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

fn ensure_simple_fixture_built() -> PathBuf {
    let binary = Path::new("examples/cli_simple/target/debug/cli_simple");
    if !binary.is_file() {
        let status = Command::new("cargo")
            .args(["build", "--manifest-path", "examples/cli_simple/Cargo.toml"])
            .status()
            .expect("failed to invoke cargo build for cli_simple example");
        assert!(
            status.success(),
            "building examples/cli_simple failed with status {status:?}"
        );
    }
    binary
        .canonicalize()
        .expect("cli_simple binary path should resolve")
}

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn temp_script_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    env::temp_dir().join(format!("dbac_{label}_{}_{nanos}.dbac", process::id()))
}

fn assert_simple_output(stdout: &str) {
    assert!(
        stdout.contains("verify_user"),
        "expected stopped function verify_user in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("alice"),
        "expected pretty-printed String/struct field 'alice' in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("\"secret-token\""),
        "expected pretty-printed String token in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("compute_score"),
        "expected compute_score breakpoint stop in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("compute_score returned: 35"),
        "expected compute_score return value 35 in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("last_return: 35"),
        "expected last_return() to report 35 in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("hello alice (level-3, tags=3)"),
        "expected verify_user AuthResult return value in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("+++ RESUME"),
        "expected +++ RESUME line in stdout:\n{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("compute_score returned: 35")),
        "expected unprefixed script print() line in stdout:\n{stdout}"
    );
}

#[test]
fn gdb_backend_override_runs_simple_debug_script_end_to_end() {
    ensure_simple_fixture_built();

    let output = dbac_cmd()
        .args([
            "--backend",
            "gdb",
            "examples/cli_simple/dbacs/cli_simple.dbac",
        ])
        .output()
        .expect("failed to execute dbac --backend gdb against simple fixture");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac --backend gdb exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert_simple_output(&stdout);
}

#[test]
fn gdb_script_backend_runs_simple_without_cli_override() {
    let binary = ensure_simple_fixture_built();
    let main_rs = Path::new("examples/cli_simple/src/main.rs")
        .canonicalize()
        .expect("cli_simple main.rs path should resolve");
    let script_path = temp_script_path("gdb_simple_native");
    let script = format!(
        r#"
target({program:?}, backend = "gdb", timeout_ms = 15000)

breakpoint("{main_rs}:27")
breakpoint(function = "cli_simple::compute_score")

start()

hit = wait_break("{main_rs}:27")
print("stopped at:", hit.function, hit.file, hit.line)
show("user.name")
show("token")
show("greeting")
show("tags")
show_locals()

compute_stop = wait_break()
print("compute stop:", compute_stop.function, compute_stop.line)
score_ret = step_out()
print("compute_score returned:", score_ret)
prev = last_return()
print("last_return:", prev)

verify_ret = step_out()
print("verify_user returned:", verify_ret)

resume()
"#,
        program = binary.to_string_lossy(),
        main_rs = main_rs.to_string_lossy(),
    );
    fs::write(&script_path, script).expect("failed to write temp gdb script");

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to execute dbac with backend = gdb");

    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert_simple_output(&stdout);
}

#[test]
fn gdb_verbose_emits_dap_traffic_to_stderr() {
    ensure_simple_fixture_built();

    let output = dbac_cmd()
        .args([
            "--verbose",
            "--backend",
            "gdb",
            "examples/cli_simple/dbacs/cli_simple.dbac",
        ])
        .output()
        .expect("failed to execute dbac --verbose --backend gdb against simple fixture");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac --verbose --backend gdb exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stderr.contains("[dap]")
            && stderr.contains("initialize")
            && stderr.contains("stopAtBeginningOfMainSubprogram"),
        "expected verbose GDB DAP traffic on stderr, got:\n{stderr}"
    );
}
