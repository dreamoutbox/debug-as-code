use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process;
use std::process::Command;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use dbac::http::CurlBody;
use dbac::http::CurlRequest;
use dbac::script::BackendKind;
use dbac::script::BreakLocation;
use dbac::script::RecordedAction;
use dbac::script::StepKind;
use dbac::script::TargetSpec;
use dbac::script::check_script;
use dbac::script::check_script_with_backend;

const EXAMPLE_SCRIPT: &str = r#"
USER = "admin"
PASS = secret_env("API_PASSWORD")
BASE = env("BASE_URL", default = "http://localhost:8080")

target(
    "./target/debug/my-server",
    args = ["--port", "8080"],
    env = {"RUST_LOG": "debug"},
    backend = "lldb",
    timeout_ms = 30000,
)

breakpoint("src/auth.rs:42")
breakpoint(function = "my_server::auth::verify_password")

start()
wait_http(BASE + "/health")
sleep(250)

login = curl(
    url = BASE + "/login",
    method = "POST",
    auth = USER + ":" + PASS,
    body_json = {"remember": True},
)

stop = wait_break("src/auth.rs:42")
print(stop.function, stop.file, stop.line)

show("username")
roles = value("user.roles")
print("roles:", roles)
show_locals()

step_over()
step_into()
ret = step_out()
print("verify_password returned", ret)
prev = last_return()
print("last return:", prev)

resume()

resp = login.wait()
expect(resp.status == 200, "login should succeed")
expect("token" in resp.body)

for i in range(2):
    curl(url = BASE + "/ping/" + str(i), method = "GET")
    wait_break("src/auth.rs:42")
    show("attempts")
    resume()
"#;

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
fn full_example_script_records_expected_actions_in_order() {
    let actions = check_script(Path::new("debug-login.dbac"), EXAMPLE_SCRIPT)
        .expect("example script should validate cleanly");

    let expected_env = BTreeMap::from([("RUST_LOG".to_owned(), "debug".to_owned())]);
    let expected = vec![
        RecordedAction::SecretEnv {
            name: "API_PASSWORD".to_owned(),
        },
        RecordedAction::Env {
            name: "BASE_URL".to_owned(),
            default: Some("http://localhost:8080".to_owned()),
        },
        RecordedAction::Target(TargetSpec {
            program: "./target/debug/my-server".to_owned(),
            args: vec!["--port".to_owned(), "8080".to_owned()],
            env: expected_env,
            cwd: None,
            backend: BackendKind::Lldb,
            timeout: Duration::from_secs(30),
        }),
        RecordedAction::Breakpoint(BreakLocation::FileLine {
            file: "src/auth.rs".to_owned(),
            line: 42,
        }),
        RecordedAction::Breakpoint(BreakLocation::Function(
            "my_server::auth::verify_password".to_owned(),
        )),
        RecordedAction::Start,
        RecordedAction::WaitHttp {
            url: "http://localhost:8080/health".to_owned(),
            timeout: None,
        },
        RecordedAction::Sleep {
            duration: Duration::from_millis(250),
        },
        RecordedAction::Curl(CurlRequest {
            url: "http://localhost:8080/login".to_owned(),
            method: "POST".to_owned(),
            headers: BTreeMap::new(),
            body: Some(CurlBody::Json(r#"{"remember":true}"#.to_owned())),
            auth: Some("admin:****".to_owned()),
        }),
        RecordedAction::WaitBreak {
            location: Some(BreakLocation::FileLine {
                file: "src/auth.rs".to_owned(),
                line: 42,
            }),
            timeout: None,
        },
        RecordedAction::Show {
            expr: "username".to_owned(),
        },
        RecordedAction::Value {
            expr: "user.roles".to_owned(),
        },
        RecordedAction::ShowLocals,
        RecordedAction::Step(StepKind::Over),
        RecordedAction::Step(StepKind::Into),
        RecordedAction::Step(StepKind::Out),
        RecordedAction::LastReturn,
        RecordedAction::Resume,
        RecordedAction::WaitRequest { id: 0 },
        RecordedAction::Expect {
            condition: true,
            message: "login should succeed".to_owned(),
        },
        RecordedAction::Expect {
            condition: false,
            message: String::new(),
        },
        RecordedAction::Curl(CurlRequest {
            url: "http://localhost:8080/ping/0".to_owned(),
            method: "GET".to_owned(),
            headers: BTreeMap::new(),
            body: None,
            auth: None,
        }),
        RecordedAction::WaitBreak {
            location: Some(BreakLocation::FileLine {
                file: "src/auth.rs".to_owned(),
                line: 42,
            }),
            timeout: None,
        },
        RecordedAction::Show {
            expr: "attempts".to_owned(),
        },
        RecordedAction::Resume,
        RecordedAction::Curl(CurlRequest {
            url: "http://localhost:8080/ping/1".to_owned(),
            method: "GET".to_owned(),
            headers: BTreeMap::new(),
            body: None,
            auth: None,
        }),
        RecordedAction::WaitBreak {
            location: Some(BreakLocation::FileLine {
                file: "src/auth.rs".to_owned(),
                line: 42,
            }),
            timeout: None,
        },
        RecordedAction::Show {
            expr: "attempts".to_owned(),
        },
        RecordedAction::Resume,
    ];

    assert_eq!(actions, expected);
}

#[test]
fn syntax_error_reports_line_number() {
    let source = "start()\ndef :\n";
    let err = check_script(Path::new("broken.dbac"), source)
        .expect_err("invalid syntax on line 2 should fail to parse");
    let message = err.to_string();
    assert!(
        message.contains("broken.dbac:2"),
        "syntax error should mention file and line 2, got:\n{message}"
    );
}

#[test]
fn invalid_file_line_locations_return_errors() {
    let cases = [
        r#"breakpoint("src/main.rs")"#,
        r#"breakpoint("src/main.rs:0")"#,
        r#"breakpoint("src/main.rs:abc")"#,
        r#"breakpoint(":10")"#,
        r#"wait_break("missing_colon")"#,
    ];
    for script in cases {
        let err = check_script(Path::new("loc.dbac"), script)
            .expect_err(&format!("expected error for {script}"));
        let message = err.to_string();
        assert!(
            message.contains("loc.dbac:1"),
            "error should preserve script location, got:\n{message}"
        );
    }
}

#[test]
fn breakpoint_requires_exactly_one_of_location_or_function() {
    let err_neither = check_script(Path::new("bp.dbac"), "breakpoint()\n")
        .expect_err("breakpoint() with no args should fail");
    assert!(
        err_neither.to_string().contains("location")
            && err_neither.to_string().contains("function"),
        "expected helpful error message, got: {err_neither}"
    );

    let err_both = check_script(
        Path::new("bp.dbac"),
        r#"breakpoint(location = "src/main.rs:1", function = "main")"#,
    )
    .expect_err("breakpoint() with both args should fail");
    assert!(
        err_both.to_string().contains("not both"),
        "expected 'not both' message, got: {err_both}"
    );
}

#[test]
fn invalid_durations_return_errors() {
    let cases = [
        r#"sleep(0)"#,
        r#"sleep(-5)"#,
        r#"sleep("abc")"#,
        r#"target("./app", timeout_ms = 0)"#,
        r#"wait_http("http://localhost:8080", timeout_ms = -1)"#,
        r#"wait_break(timeout_ms = 0)"#,
    ];
    for script in cases {
        assert!(
            check_script(Path::new("dur.dbac"), script).is_err(),
            "expected duration error for {script}"
        );
    }
}

#[test]
fn unknown_backend_returns_error_even_with_override() {
    let script = r#"target("./app", backend = "windbg")"#;
    let err =
        check_script(Path::new("backend.dbac"), script).expect_err("unknown backend should fail");
    let message = err.to_string();
    assert!(
        message.contains("windbg") && message.contains("lldb") && message.contains("gdb"),
        "error should name unknown backend and valid options, got:\n{message}"
    );

    assert!(
        check_script_with_backend(Path::new("backend.dbac"), script, Some(BackendKind::Gdb))
            .is_err(),
        "unknown backend in script must still be rejected with CLI override"
    );
}

#[test]
fn structured_curl_validation_and_legacy_list_rejection() {
    let cases = [
        r#"curl([])"#,
        r#"curl(["http://localhost:8080"])"#,
        r#"curl("")"#,
        r#"curl("http://localhost:8080", method = "")"#,
        r#"curl("http://localhost:8080", auth = "")"#,
        r#"curl("http://localhost:8080", headers = {"": "v"})"#,
        r#"curl("http://localhost:8080", headers = {"X-Bad": "a\nb"})"#,
        r#"curl("http://localhost:8080", files = [])"#,
        r#"curl("http://localhost:8080", files = [""])"#,
        r#"curl("http://localhost:8080", body_json = {"a": 1}, body_text = "hi")"#,
        r#"curl("http://localhost:8080", body_json = {"a": 1}, files = ["a.txt"])"#,
        r#"curl("http://localhost:8080", body_text = "hi", files = ["a.txt"])"#,
    ];
    for script in cases {
        assert!(
            check_script(Path::new("curl.dbac"), script).is_err(),
            "expected validation error for {script}"
        );
    }
}

#[test]
fn backend_override_replaces_recorded_target_backend() {
    let script = r#"target("./app", backend = "lldb")"#;
    let actions =
        check_script_with_backend(Path::new("override.dbac"), script, Some(BackendKind::Gdb))
            .expect("override script should pass");

    assert_eq!(
        actions,
        vec![RecordedAction::Target(TargetSpec {
            program: "./app".to_owned(),
            args: Vec::new(),
            env: BTreeMap::new(),
            cwd: None,
            backend: BackendKind::Gdb,
            timeout: Duration::from_secs(30),
        })]
    );
}

#[test]
fn value_types_expose_expected_stub_attributes() {
    let script = r#"
stop = wait_break("src/lib.rs:9")
expect(stop.file == "src/lib.rs", "stop.file mismatch")
expect(stop.line == 9, "stop.line mismatch")
expect(stop.function == "<stub>", "stop.function mismatch")

resp = curl("http://localhost:8080").wait()
expect(resp.status == 200, "resp.status mismatch")
expect(resp.body == "<stub:body>", "resp.body mismatch")
expect(resp.duration_ms == 0, "resp.duration_ms mismatch")

missing = env("NO_SUCH_VAR")
expect(missing == "<env:NO_SUCH_VAR>", "env stub mismatch")
"#;

    let actions =
        check_script(Path::new("values.dbac"), script).expect("value attribute script should pass");

    for action in actions {
        if let RecordedAction::Expect { condition, message } = action {
            assert!(condition, "stub expectation failed: {message}");
        }
    }
}

#[test]
fn cli_check_prints_action_plan_and_exits_zero() {
    let script_path = temp_script_path("check_ok");
    fs::write(&script_path, EXAMPLE_SCRIPT).expect("failed to write temp script");

    let output = dbac_cmd()
        .args(["--check", "--backend", "gdb"])
        .arg(&script_path)
        .output()
        .expect("failed to execute dbac --check");

    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    assert!(
        output.status.success(),
        "dbac --check should exit 0, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_snippets = [
        "secret_env(API_PASSWORD)",
        "env(BASE_URL, default=http://localhost:8080)",
        "target(./target/debug/my-server, args=[\"--port\", \"8080\"], backend=gdb, timeout_ms=30000",
        "breakpoint(src/auth.rs:42)",
        "breakpoint(function=my_server::auth::verify_password)",
        "start()",
        "wait_http(http://localhost:8080/health)",
        "sleep(250)",
        "wait_break(src/auth.rs:42)",
        "show(username)",
        "value(user.roles)",
        "show_locals()",
        "step_over()",
        "step_into()",
        "step_out()",
        "last_return()",
        "resume()",
        "request[0].wait()",
        "expect(true, \"login should succeed\")",
    ];
    for snippet in expected_snippets {
        assert!(
            stdout.contains(snippet),
            "dbac --check stdout missing '{snippet}'; got:\n{stdout}"
        );
    }
}

#[test]
fn cli_check_invalid_script_exits_one_with_error_message() {
    let script_path = temp_script_path("check_bad");
    fs::write(&script_path, "start()\nbreakpoint(\"bad\")\n").expect("failed to write temp script");

    let output = dbac_cmd()
        .arg("--check")
        .arg(&script_path)
        .output()
        .expect("failed to execute dbac --check on invalid script");

    let _ = fs::remove_file(&script_path); // Best-effort cleanup of temporary test file.

    assert_eq!(
        output.status.code(),
        Some(1),
        "invalid script should exit 1, got {:?}, stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("invalid breakpoint location") && stderr.contains(":2"),
        "stderr should describe error with line number, got:\n{stderr}"
    );
}

#[test]
fn start_and_stop_variants_validate_and_run_builtin_is_removed() {
    let script = r#"
start()
stop()
stop(kill = True)
stop(kill = False, timeout_ms = 2000)
stop(kill = True, timeout_ms = 500)
"#;
    let actions = check_script(Path::new("lifecycle.dbac"), script)
        .expect("start/stop variants should pass check mode");
    assert_eq!(
        actions,
        vec![
            RecordedAction::Start,
            RecordedAction::Stop {
                kill: false,
                timeout: None,
            },
            RecordedAction::Stop {
                kill: true,
                timeout: None,
            },
            RecordedAction::Stop {
                kill: false,
                timeout: Some(Duration::from_secs(2)),
            },
            RecordedAction::Stop {
                kill: true,
                timeout: Some(Duration::from_millis(500)),
            },
        ]
    );
    assert_eq!(actions[0].to_string(), "start()");
    assert_eq!(actions[1].to_string(), "stop()");
    assert_eq!(actions[2].to_string(), "stop(kill=true)");
    assert_eq!(actions[3].to_string(), "stop(timeout_ms=2000)");
    assert_eq!(actions[4].to_string(), "stop(kill=true, timeout_ms=500)");

    assert!(
        check_script(Path::new("bad_stop.dbac"), "stop(timeout_ms = 0)").is_err(),
        "zero stop timeout_ms must fail validation"
    );
    assert!(
        check_script(Path::new("bad_stop_arg.dbac"), r#"stop(timeout = "1s")"#).is_err(),
        "old timeout string argument must fail validation"
    );
    assert!(
        check_script(Path::new("old_run.dbac"), "run()\n").is_err(),
        "removed run() builtin must fail validation"
    );
}

#[test]
fn shell_builtin_defaults_kwargs_stub_and_validation() {
    let script = r#"
res = shell("echo hi")
expect(res.exit_code == 0, "shell stub exit_code mismatch")
expect(res.stdout == "<stub:stdout>", "shell stub stdout mismatch")
expect(res.stderr == "", "shell stub stderr mismatch")
expect(res.duration_ms == 0, "shell stub duration_ms mismatch")

shell("env", cwd = "subdir", env = {"FOO": "bar"}, timeout_ms = 1500, check = False)
"#;

    let actions =
        check_script(Path::new("shell_ok.dbac"), script).expect("shell() check script should pass");

    assert_eq!(
        actions,
        vec![
            RecordedAction::Shell {
                cmd: "echo hi".to_owned(),
                cwd: None,
                env: BTreeMap::new(),
                timeout: None,
                check: true,
            },
            RecordedAction::Expect {
                condition: true,
                message: "shell stub exit_code mismatch".to_owned(),
            },
            RecordedAction::Expect {
                condition: true,
                message: "shell stub stdout mismatch".to_owned(),
            },
            RecordedAction::Expect {
                condition: true,
                message: "shell stub stderr mismatch".to_owned(),
            },
            RecordedAction::Expect {
                condition: true,
                message: "shell stub duration_ms mismatch".to_owned(),
            },
            RecordedAction::Shell {
                cmd: "env".to_owned(),
                cwd: Some("subdir".to_owned()),
                env: BTreeMap::from([("FOO".to_owned(), "bar".to_owned())]),
                timeout: Some(Duration::from_millis(1500)),
                check: false,
            },
        ]
    );

    assert_eq!(actions[0].to_string(), r#"shell("echo hi")"#);
    assert_eq!(
        actions[5].to_string(),
        r#"shell("env", cwd=subdir, env={"FOO": "bar"}, timeout_ms=1500, check=false)"#
    );

    let invalid_cases = [
        r#"shell("")"#,
        r#"shell("   ")"#,
        r#"shell("echo hi", cwd = "")"#,
        r#"shell("echo hi", timeout_ms = 0)"#,
        r#"shell("echo hi", timeout_ms = -10)"#,
    ];
    for bad in invalid_cases {
        assert!(
            check_script(Path::new("shell_bad.dbac"), bad).is_err(),
            "expected validation error for {bad}"
        );
    }
}

#[test]
fn stack_frame_builtins_validate_and_expose_stub_attributes() {
    let script = r#"
frames = stack()
expect(len(frames) == 1, "stub stack should contain 1 frame")
expect(frames[0].index == 0, "frame index mismatch")
expect(frames[0].function == "<stub>", "frame function mismatch")
expect(frames[0].file == "<stub>", "frame file mismatch")
expect(frames[0].line == 0, "frame line mismatch")
expect(frames[0].column == 0, "frame column mismatch")

stack(limit = 5)
show_stack()
show_stack(limit = 3)

sel_by_int = select_frame(1)
expect(sel_by_int.index == 1, "select_frame(1) index mismatch")
sel_by_frame = select_frame(frames[0])
expect(sel_by_frame.index == 0, "select_frame(frame) index mismatch")

loc = locals()
expect(len(loc) == 0, "stub locals should be empty")
arg = args()
expect(len(arg) == 0, "stub args should be empty")
show_args()
"#;

    let actions = check_script(Path::new("frames.dbac"), script)
        .expect("stack frame script should pass check mode");

    assert!(actions.contains(&RecordedAction::Stack { limit: None }));
    assert!(actions.contains(&RecordedAction::Stack { limit: Some(5) }));
    assert!(actions.contains(&RecordedAction::ShowStack { limit: None }));
    assert!(actions.contains(&RecordedAction::ShowStack { limit: Some(3) }));
    assert!(actions.contains(&RecordedAction::SelectFrame { index: 1 }));
    assert!(actions.contains(&RecordedAction::SelectFrame { index: 0 }));
    assert!(actions.contains(&RecordedAction::Locals));
    assert!(actions.contains(&RecordedAction::Args));
    assert!(actions.contains(&RecordedAction::ShowArgs));

    for action in &actions {
        if let RecordedAction::Expect { condition, message } = action {
            assert!(condition, "stub expectation failed: {message}");
        }
    }

    let invalid_cases = [
        r#"stack(limit = 0)"#,
        r#"stack(limit = -2)"#,
        r#"show_stack(limit = 0)"#,
        r#"show_stack(limit = -1)"#,
        r#"select_frame(-1)"#,
        r#"select_frame("bad")"#,
    ];
    for bad in invalid_cases {
        assert!(
            check_script(Path::new("frames_bad.dbac"), bad).is_err(),
            "expected validation error for {bad}"
        );
    }
}
