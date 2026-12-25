use std::io;
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;

use serde_json::Value;
use serde_json::json;

use crate::backend::StopOutcome;
use crate::report::JsonReporter;
use crate::report::ReportEvent;
use crate::report::Reporter;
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
fn emits_valid_ndjson_with_expected_tags_and_redacts_secrets() {
    let buffer = SharedBuffer::default();
    let redactor = Redactor::new();
    redactor.register_secret("top-secret");
    let mut reporter = JsonReporter::new(Box::new(buffer.clone()), redactor);

    reporter.on_target_start("./bin/top-secret");
    reporter.on_target_stop(StopOutcome::Graceful);
    reporter.on_target_stop(StopOutcome::ForceKilled);
    reporter.on_target_stop(StopOutcome::ForceKilledAfterTimeout);
    reporter.on_stop("src/top-secret.rs", 22, "verify_top-secret");
    reporter.on_show("expr_top-secret", "\"top-secret\"");
    reporter.on_locals(&[
        ("level".to_owned(), "3".to_owned()),
        ("key_top-secret".to_owned(), "\"top-secret\"".to_owned()),
    ]);
    reporter.on_step(StepKind::Over, "src/main.rs", 23, "fn_top-secret");
    reporter.on_step(StepKind::Into, "src/main.rs", 8, "compute_score");
    reporter.on_step(StepKind::Out, "src/main.rs", 27, "verify_user");
    reporter.on_return_value("ret=top-secret");
    reporter.on_resume();
    reporter.on_print("token=top-secret\nline2");
    reporter.on_info("curl -u admin:top-secret");
    reporter.on_error("bad top-secret");
    reporter.on_stack_trace(&[
        "verify_user (src/main.rs:27)".to_owned(),
        "main (arg=top-secret)".to_owned(),
    ]);
    reporter.on_frame_select(1, "src/top-secret.rs", 27, "verify_top-secret");
    reporter.on_args(&[
        ("level".to_owned(), "3".to_owned()),
        ("arg_top-secret".to_owned(), "\"top-secret\"".to_owned()),
    ]);
    reporter.on_shell_start("echo top-secret");
    reporter.on_shell_result("echo top-secret", 3, 45);
    reporter.emit_event(&ReportEvent::Action {
        action:
            "curl(url=\"http://127.0.0.1:8080/login\", method=\"POST\", auth=\"admin:top-secret\")"
                .to_owned(),
    });

    let output = buffer.contents();
    assert!(
        !output.contains("top-secret"),
        "secret leaked in JSON reporter output:\n{output}"
    );

    let events: Vec<Value> = output
        .lines()
        .map(|line| {
            serde_json::from_str(line)
                .unwrap_or_else(|err| panic!("invalid JSON line '{line}': {err}"))
        })
        .collect();

    let expected = vec![
        json!({"event": "target_start", "program": "./bin/****"}),
        json!({"event": "target_stop", "killed": false, "escalated": false}),
        json!({"event": "target_stop", "killed": true, "escalated": false}),
        json!({"event": "target_stop", "killed": true, "escalated": true}),
        json!({"event": "stop", "file": "src/****.rs", "line": 22, "function": "verify_****"}),
        json!({"event": "show", "expr": "expr_****", "value": "\"****\""}),
        json!({
            "event": "locals",
            "variables": [
                {"name": "level", "value": "3"},
                {"name": "key_****", "value": "\"****\""},
            ]
        }),
        json!({"event": "step", "kind": "over", "file": "src/main.rs", "line": 23, "function": "fn_****"}),
        json!({"event": "step", "kind": "into", "file": "src/main.rs", "line": 8, "function": "compute_score"}),
        json!({"event": "step", "kind": "out", "file": "src/main.rs", "line": 27, "function": "verify_user"}),
        json!({"event": "return_value", "value": "ret=****"}),
        json!({"event": "resume"}),
        json!({"event": "print", "text": "token=****\nline2"}),
        json!({"event": "info", "message": "curl -u admin:****"}),
        json!({"event": "error", "message": "bad ****"}),
        json!({
            "event": "stack_trace",
            "frames": [
                "verify_user (src/main.rs:27)",
                "main (arg=****)",
            ]
        }),
        json!({"event": "frame", "index": 1, "file": "src/****.rs", "line": 27, "function": "verify_****"}),
        json!({
            "event": "args",
            "variables": [
                {"name": "level", "value": "3"},
                {"name": "arg_****", "value": "\"****\""},
            ]
        }),
        json!({"event": "shell", "command": "echo ****", "exit_code": 3, "duration_ms": 45}),
        json!({"event": "action", "action": "curl(url=\"http://127.0.0.1:8080/login\", method=\"POST\", auth=\"admin:****\")"}),
    ];

    assert_eq!(events, expected);
}
