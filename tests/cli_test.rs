use std::env;
use std::fs;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

#[test]
fn help_lists_expected_flags() {
    let output = dbac_cmd()
        .arg("--help")
        .output()
        .expect("failed to execute dbac --help");

    assert!(
        output.status.success(),
        "dbac --help should exit 0, got status {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    for flag in ["--format", "--verbose", "--backend", "--check", "--help-ai"] {
        assert!(
            stdout.contains(flag),
            "dbac --help output missing expected flag {flag}; got:\n{stdout}"
        );
    }
    assert!(
        stdout.contains("dbac --help-ai"),
        "dbac --help should direct AI agents to `dbac --help-ai`; got:\n{stdout}"
    );
}

#[test]
fn help_ai_prints_embedded_markdown_guide_and_exits_zero() {
    let expected = fs::read_to_string("docs/ai-guide.md").expect("docs/ai-guide.md should exist");
    let output = dbac_cmd()
        .arg("--help-ai")
        .output()
        .expect("failed to execute dbac --help-ai");

    assert!(
        output.status.success(),
        "dbac --help-ai should exit 0, got status {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout, expected,
        "dbac --help-ai output must match docs/ai-guide.md verbatim"
    );
}

#[test]
fn missing_script_exits_with_code_2() {
    let missing_path = "missing.dbac";
    let output = dbac_cmd()
        .arg(missing_path)
        .output()
        .expect("failed to execute dbac with missing script");

    assert_eq!(
        output.status.code(),
        Some(2),
        "missing script should exit with code 2, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(missing_path),
        "stderr should mention missing path '{missing_path}', got:\n{stderr}"
    );
}

#[test]
fn existing_empty_script_exits_zero() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    let script_path = env::temp_dir().join(format!("dbac_empty_{}_{nanos}.dbac", process::id()));
    fs::write(&script_path, "").expect("failed to create temporary empty script");

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("failed to execute dbac with empty script");

    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    assert!(
        output.status.success(),
        "existing empty script should exit 0, got status {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
