use std::io;
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;

use crate::backend::StopOutcome;
use crate::report::Reporter;
use crate::report::TextReporter;
use crate::script::StepKind;
use crate::vars::Redactor;

#[derive(Clone, Default)]
struct SharedBuffer {
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl SharedBuffer {
    fn contents(&self) -> String {
        let guard = self.bytes.lock().expect("buffer mutex poisoned");
        String::from_utf8(guard.clone()).expect("report output must be utf-8")
    }
}

impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut guard = self.bytes.lock().expect("buffer mutex poisoned");
        guard.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn formats_all_events_and_redacts_secrets() {
    let buffer = SharedBuffer::default();
    let redactor = Redactor::new();
    redactor.register_secret("top-secret");
    let mut reporter = TextReporter::new(Box::new(buffer.clone()), redactor);

    reporter.on_target_start("./bin/top-secret");
    reporter.on_stop("src/main.rs", 22, "verify_user");
    reporter.on_show("token", "\"top-secret\"");
    reporter.on_locals(&[
        ("level".to_owned(), "3".to_owned()),
        ("token".to_owned(), "\"top-secret\"".to_owned()),
    ]);
    reporter.on_step(StepKind::Over, "src/main.rs", 23, "verify_user");
    reporter.on_step(StepKind::Into, "src/main.rs", 8, "compute_score");
    reporter.on_step(StepKind::Out, "src/main.rs", 27, "verify_user");
    reporter.on_return_value("35");
    reporter.on_resume();
    reporter.on_print("token=top-secret");
    reporter.on_info("connected");
    reporter.on_error("bad top-secret");
    reporter.on_stack_trace(&[
        "verify_user (src/main.rs:27)".to_owned(),
        "main (token=top-secret)".to_owned(),
    ]);
    reporter.on_frame_select(1, "src/top-secret.rs", 27, "verify_top-secret");
    reporter.on_args(&[
        ("level".to_owned(), "3".to_owned()),
        ("token".to_owned(), "\"top-secret\"".to_owned()),
    ]);
    reporter.on_shell_start("echo top-secret");
    reporter.on_shell_result("echo top-secret", 0, 12);
    reporter.on_target_stop(StopOutcome::Graceful);
    reporter.on_target_stop(StopOutcome::ForceKilled);
    reporter.on_target_stop(StopOutcome::ForceKilledAfterTimeout);

    let output = buffer.contents();
    assert!(
        !output.contains("top-secret"),
        "secret leaked in reporter output:\n{output}"
    );
    let expected = "\
+++ START ./bin/****
+++ STOP src/main.rs:22 verify_user
+++ token = \"****\"
+++ LOCALS:
+++   level = 3
+++   token = \"****\"
+++ STEP over -> src/main.rs:23 verify_user
+++ STEP into -> src/main.rs:8 compute_score
+++ STEP out -> src/main.rs:27 verify_user
+++ RETURN 35
+++ RESUME
token=****
+++ connected
+++ ERROR bad ****
+++ STACK:
+++   verify_user (src/main.rs:27)
+++   main (token=****)
+++ FRAME #1 src/****.rs:27 verify_****
+++ ARGS:
+++   level = 3
+++   token = \"****\"
+++ SHELL echo ****
+++ SHELL exit=0 duration_ms=12
+++ STOP_TARGET graceful
+++ STOP_TARGET killed
+++ STOP_TARGET killed (timeout)
";
    assert_eq!(output, expected);
}
