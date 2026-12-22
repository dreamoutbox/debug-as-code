use std::path::Path;

use crate::engine::debug_session::paths_match;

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
