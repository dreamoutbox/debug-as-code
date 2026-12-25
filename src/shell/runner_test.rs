use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::process;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use crate::shell::ShellError;
use crate::shell::ShellOptions;
use crate::shell::run_shell_command;

fn default_options(timeout: Duration) -> ShellOptions {
    ShellOptions {
        cwd: env::current_dir().expect("current_dir should exist"),
        env: BTreeMap::new(),
        timeout,
    }
}

#[test]
fn captures_stdout_stderr_and_exit_code() {
    let options = default_options(Duration::from_secs(5));
    let result = run_shell_command("printf 'out-line'; printf 'err-line' >&2", &options, None)
        .expect("shell command should succeed");

    assert_eq!(result.exit_code, 0);
    assert_eq!(result.stdout, "out-line");
    assert_eq!(result.stderr, "err-line");
}

#[test]
fn returns_non_zero_exit_code_without_failing() {
    let options = default_options(Duration::from_secs(5));
    let result = run_shell_command("echo boom >&2; exit 7", &options, None)
        .expect("runner should return ShellResult for non-zero exit");

    assert_eq!(result.exit_code, 7);
    assert_eq!(result.stderr.trim(), "boom");
}

#[test]
fn honors_custom_cwd_and_env() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock before unix epoch")
        .as_nanos();
    let dir = env::temp_dir().join(format!("dbac_shell_test_{}_{nanos}", process::id()));
    fs::create_dir_all(&dir).expect("failed to create temp dir");

    let options = ShellOptions {
        cwd: dir.clone(),
        env: BTreeMap::from([("DBAC_SHELL_VAR".to_owned(), "hello-env".to_owned())]),
        timeout: Duration::from_secs(5),
    };
    let result = run_shell_command("pwd; printf '%s' \"$DBAC_SHELL_VAR\"", &options, None)
        .expect("shell command with cwd and env should succeed");

    let _ = fs::remove_dir_all(&dir); // Best-effort cleanup of temporary test directory.

    assert_eq!(result.exit_code, 0);
    let mut lines = result.stdout.lines();
    assert_eq!(
        lines.next(),
        Some(dir.to_string_lossy().as_ref()),
        "unexpected pwd output: {:?}",
        result.stdout
    );
    assert_eq!(lines.next(), Some("hello-env"));
}

#[test]
fn kills_command_when_timeout_expires() {
    let options = default_options(Duration::from_millis(120));
    let err = run_shell_command("sleep 10", &options, None)
        .expect_err("sleeping command should time out");

    assert!(
        matches!(err, ShellError::Timeout { .. }),
        "expected Timeout error, got {err:?}"
    );
}

#[test]
fn cancels_command_when_interrupted_flag_is_set() {
    let flag = Arc::new(AtomicBool::new(false));
    let trigger = Arc::clone(&flag);
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(60));
        trigger.store(true, Ordering::SeqCst);
    });

    let options = default_options(Duration::from_secs(10));
    let err = run_shell_command("sleep 10", &options, Some(&flag))
        .expect_err("sleeping command should cancel on interrupt");

    let _ = handle.join(); // Wait for trigger thread cleanup.
    assert!(
        matches!(err, ShellError::Interrupted),
        "expected Interrupted error, got {err:?}"
    );
}
