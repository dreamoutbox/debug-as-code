use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use crate::engine::DebugSession;
use crate::engine::EngineError;
use crate::engine::FrameInfo;
use crate::engine::debug_session::format_indexed_stack_frame;
use crate::engine::debug_session::paths_match;
use crate::report::TextReporter;
use crate::shell::ShellError;
use crate::vars::Redactor;

fn test_session() -> DebugSession {
    let redactor = Redactor::new();
    let reporter = Box::new(TextReporter::new(
        Box::new(std::io::sink()),
        redactor.clone(),
    ));
    DebugSession::new(PathBuf::from("."), None, redactor, reporter, false)
}

#[test]
fn paths_match_accepts_suffix_and_dot_slash_prefix() {
    let script_dir = Path::new("tests/fixtures/simple");
    assert!(paths_match(
        "/abs/path/tests/fixtures/simple/src/main.rs",
        "src/main.rs",
        script_dir
    ));
    assert!(paths_match(
        "/abs/path/tests/fixtures/simple/src/main.rs",
        "./src/main.rs",
        script_dir
    ));
}

#[test]
fn paths_match_rejects_different_files() {
    let script_dir = Path::new("tests/fixtures/simple");
    assert!(!paths_match(
        "/abs/path/src/other_main.rs",
        "src/main.rs",
        script_dir
    ));
    assert!(!paths_match(
        "/abs/path/src/xmain.rs",
        "main.rs",
        script_dir
    ));
}

#[test]
fn start_before_target_and_stop_before_start_return_expected_errors() {
    let mut session = test_session();
    assert!(matches!(session.start(), Err(EngineError::TargetNotSet)));
    assert!(matches!(
        session.stop(false, None),
        Err(EngineError::SessionNotRunning)
    ));
}

#[test]
fn run_shell_checks_exit_code_and_redacts_secrets() {
    let redactor = Redactor::new();
    redactor.register_secret("pw-secret");
    let reporter = Box::new(TextReporter::new(
        Box::new(std::io::sink()),
        redactor.clone(),
    ));
    let mut session = DebugSession::new(PathBuf::from("."), None, redactor, reporter, false);

    let ok = session
        .run_shell("printf 'hello'", None, &BTreeMap::new(), None, true)
        .expect("echo shell command should succeed");
    assert_eq!(ok.exit_code, 0);
    assert_eq!(ok.stdout, "hello");

    let unchecked = session
        .run_shell("echo oops >&2; exit 4", None, &BTreeMap::new(), None, false)
        .expect("unchecked non-zero command should return result");
    assert_eq!(unchecked.exit_code, 4);

    let checked_err = session
        .run_shell(
            "echo pw-secret >&2; exit 5",
            None,
            &BTreeMap::new(),
            None,
            true,
        )
        .expect_err("checked non-zero command should error");
    match checked_err {
        EngineError::Shell(ShellError::NonZeroExit { exit_code, stderr }) => {
            assert_eq!(exit_code, 5);
            assert!(!stderr.contains("pw-secret"), "secret leaked: {stderr}");
            assert!(stderr.contains("****"), "expected redaction: {stderr}");
        }
        other => panic!("expected NonZeroExit, got {other:?}"),
    }
}

#[test]
fn frame_and_inspection_methods_return_not_stopped_when_idle() {
    let mut session = test_session();
    assert!(matches!(
        session.active_frame_id(),
        Err(EngineError::NotStopped)
    ));
    assert!(matches!(session.stack(None), Err(EngineError::NotStopped)));
    assert!(matches!(
        session.show_stack(None),
        Err(EngineError::NotStopped)
    ));
    assert!(matches!(
        session.select_frame(0),
        Err(EngineError::NotStopped)
    ));
    assert!(matches!(session.locals(), Err(EngineError::NotStopped)));
    assert!(matches!(session.args(), Err(EngineError::NotStopped)));
    assert!(matches!(session.show_args(), Err(EngineError::NotStopped)));
}

#[test]
fn format_indexed_stack_frame_marks_active_frame_and_handles_missing_location() {
    let active = FrameInfo {
        index: 0,
        frame_id: 100,
        file: "src/main.rs".to_owned(),
        line: 9,
        column: 17,
        function: "cli_simple::compute_score".to_owned(),
    };
    let caller = FrameInfo {
        index: 1,
        frame_id: 101,
        file: "src/main.rs".to_owned(),
        line: 27,
        column: 17,
        function: "cli_simple::verify_user".to_owned(),
    };
    let no_source = FrameInfo {
        index: 2,
        frame_id: 102,
        file: String::new(),
        line: 0,
        column: 0,
        function: "_start".to_owned(),
    };

    assert_eq!(
        format_indexed_stack_frame(&active, true),
        "* #0 cli_simple::compute_score (src/main.rs:9)"
    );
    assert_eq!(
        format_indexed_stack_frame(&caller, false),
        "  #1 cli_simple::verify_user (src/main.rs:27)"
    );
    assert_eq!(format_indexed_stack_frame(&no_source, false), "  #2 _start");
}
