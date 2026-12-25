use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use crate::engine::DebugSession;
use crate::engine::EngineError;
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
