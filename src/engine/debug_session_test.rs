use std::path::Path;
use std::path::PathBuf;

use crate::engine::DebugSession;
use crate::engine::EngineError;
use crate::engine::debug_session::paths_match;
use crate::report::TextReporter;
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
