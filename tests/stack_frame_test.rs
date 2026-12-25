use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde_json::Value;

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn ensure_cli_simple_built() -> PathBuf {
    let binary = Path::new("examples/cli_simple/target/debug/cli_simple");
    if !binary.is_file() {
        let status = Command::new("cargo")
            .args(["build", "--manifest-path", "examples/cli_simple/Cargo.toml"])
            .status()
            .expect("failed to build cli_simple example");
        assert!(
            status.success(),
            "building cli_simple failed with {status:?}"
        );
    }
    binary
        .canonicalize()
        .expect("cli_simple binary path should resolve")
}

fn temp_script_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    env::temp_dir().join(format!(
        "dbac_frames_{label}_{}_{nanos}.dbac",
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
fn stack_frame_inspection_and_selection_work_on_lldb_and_gdb() {
    let binary = ensure_cli_simple_built();

    for backend in ["lldb", "gdb"] {
        let script_path = temp_script_path(&format!("frames_{backend}"));
        let script = format!(
            r#"
target({program:?}, backend = "{backend}", timeout_ms = 15000)
breakpoint(function = "cli_simple::compute_score")
start()
wait_break()

frames = stack()
expect(len(frames) >= 3, "expected at least 3 stack frames")
expect("compute_score" in frames[0].function, "frame 0 should be compute_score")
expect("verify_user" in frames[1].function, "frame 1 should be verify_user")
expect("main" in frames[2].function, "frame 2 should be main")
show_stack(limit = 5)

# Select caller frame 1 (verify_user) by index and inspect caller state.
f1 = select_frame(1)
expect("verify_user" in f1.function, "selected frame 1 should be verify_user")
show("level")
lvl = value("level")
expect(lvl == "3", "verify_user level should be 3, got " + lvl)
show("greeting")

caller_locals = locals()
expect("greeting" in caller_locals or "note" in caller_locals, "verify_user locals missing expected keys: " + str(caller_locals))
show_locals()

caller_args = args()
expect("level" in caller_args, "verify_user args should include level: " + str(caller_args))
expect("token" in caller_args, "verify_user args should include token: " + str(caller_args))
show_args()

# Select frame 0 by Frame object and verify compute_score args.
f0 = select_frame(frames[0])
expect("compute_score" in f0.function, "selected frame 0 should be compute_score")
top_args = args()
expect("base" in top_args, "compute_score args should include base: " + str(top_args))
expect("role_count" in top_args, "compute_score args should include role_count: " + str(top_args))

# Re-select frame 1, then step out and verify selection resets to frame 0 (verify_user).
select_frame(1)
step_out()
show("level")
print("FRAMES_OK_" + "{backend}")
resume()
"#,
            program = binary.to_string_lossy(),
        );
        fs::write(&script_path, script).expect("write stack frame test script");

        let output = dbac_cmd()
            .arg(&script_path)
            .output()
            .expect("execute dbac stack frame script");
        let _ = fs::remove_file(&script_path); // Best-effort cleanup of temp script.

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "backend {backend}: failed with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("+++ STACK:")
                && stdout.contains("+++ FRAME #1 ")
                && stdout.contains("+++ ARGS:")
                && stdout.contains("+++ level = 3")
                && stdout.contains(&format!("FRAMES_OK_{backend}")),
            "backend {backend}: missing expected markers in stdout:\n{stdout}"
        );
    }
}

#[test]
fn select_frame_out_of_range_exits_one() {
    let binary = ensure_cli_simple_built();
    let script_path = temp_script_path("oob");
    let script = format!(
        r#"
target({program:?}, backend = "lldb", timeout_ms = 15000)
breakpoint(function = "cli_simple::compute_score")
start()
wait_break()
select_frame(999)
"#,
        program = binary.to_string_lossy(),
    );
    fs::write(&script_path, script).expect("write oob script");

    let output = dbac_cmd()
        .arg(&script_path)
        .output()
        .expect("execute dbac oob script");
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temp script.

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(1),
        "select_frame(999) should exit 1, got {:?}, stderr:\n{stderr}",
        output.status
    );
    assert!(
        stderr.contains("out of range") && stderr.contains("999"),
        "expected out-of-range error mentioning 999, got:\n{stderr}"
    );
}

#[test]
fn json_format_emits_stack_frame_locals_and_args_events() {
    let binary = ensure_cli_simple_built();
    let script_path = temp_script_path("json");
    let script = format!(
        r#"
target({program:?}, backend = "lldb", timeout_ms = 15000)
breakpoint(function = "cli_simple::compute_score")
start()
wait_break()
show_stack(limit = 5)
select_frame(1)
show_locals()
show_args()
resume()
"#,
        program = binary.to_string_lossy(),
    );
    fs::write(&script_path, script).expect("write json frame script");

    let output = dbac_cmd()
        .args(["--format", "json"])
        .arg(&script_path)
        .output()
        .expect("execute dbac json frame script");
    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temp script.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "json frame script failed: {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );

    let events = parse_ndjson(&stdout);
    let names: Vec<&str> = events
        .iter()
        .filter_map(|item| item.get("event").and_then(Value::as_str))
        .collect();
    for expected in ["stack_trace", "frame", "locals", "args"] {
        assert!(
            names.contains(&expected),
            "missing JSON event '{expected}' in {names:?}"
        );
    }
}
