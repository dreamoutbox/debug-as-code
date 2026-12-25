use std::path::Path;
use std::process::Command;

fn ensure_simple_fixture_built() {
    let binary = Path::new("examples/cli_simple/target/debug/cli_simple");
    if binary.is_file() {
        return;
    }
    let status = Command::new("cargo")
        .args(["build", "--manifest-path", "examples/cli_simple/Cargo.toml"])
        .status()
        .expect("failed to invoke cargo build for cli_simple example");
    assert!(
        status.success(),
        "building examples/cli_simple failed with status {status:?}"
    );
}

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

#[test]
fn lldb_runs_simple_debug_script_end_to_end() {
    ensure_simple_fixture_built();

    let output = dbac_cmd()
        .arg("examples/cli_simple/dbacs/cli_simple.dbac")
        .output()
        .expect("failed to execute dbac against simple fixture");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );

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
fn lldb_verbose_emits_dap_traffic_to_stderr() {
    ensure_simple_fixture_built();

    let output = dbac_cmd()
        .args(["--verbose", "examples/cli_simple/dbacs/cli_simple.dbac"])
        .output()
        .expect("failed to execute dbac --verbose against simple fixture");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dbac --verbose exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stderr.contains("[dap]") && stderr.contains("initialize"),
        "expected verbose DAP traffic on stderr, got:\n{stderr}"
    );
}
