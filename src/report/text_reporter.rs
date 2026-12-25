use std::io;
use std::io::Write;

use crate::backend::StopOutcome;
use crate::report::Reporter;
use crate::script::StepKind;
use crate::vars::Redactor;

const LOG_PREFIX: &str = "+++ ";

/// Human-readable line reporter that masks registered secrets on every emitted line.
pub struct TextReporter {
    writer: Box<dyn Write + Send>,
    redactor: Redactor,
}

impl TextReporter {
    /// Creates a `TextReporter` writing redacted lines to `writer`.
    #[must_use]
    pub fn new(writer: Box<dyn Write + Send>, redactor: Redactor) -> Self {
        Self { writer, redactor }
    }

    /// Creates a `TextReporter` writing redacted lines to standard output.
    #[must_use]
    pub fn stdout(redactor: Redactor) -> Self {
        Self::new(Box::new(io::stdout()), redactor)
    }

    fn emit(&mut self, line: &str) {
        let masked = self.redactor.redact(line);
        if let Err(err) = writeln!(self.writer, "{masked}") {
            tracing::debug!(target: "report", %err, "failed to write report line");
            return;
        }
        if let Err(err) = self.writer.flush() {
            tracing::debug!(target: "report", %err, "failed to flush report writer");
        }
    }

    fn emit_log(&mut self, line: &str) {
        self.emit(&format!("{LOG_PREFIX}{line}"));
    }
}

impl Reporter for TextReporter {
    fn on_target_start(&mut self, program: &str) {
        self.emit_log(&format!("START {program}"));
    }

    fn on_target_stop(&mut self, outcome: StopOutcome) {
        let label = match outcome {
            StopOutcome::Graceful => "STOP_TARGET graceful",
            StopOutcome::ForceKilled => "STOP_TARGET killed",
            StopOutcome::ForceKilledAfterTimeout => "STOP_TARGET killed (timeout)",
        };
        self.emit_log(label);
    }

    fn on_stop(&mut self, file: &str, line: u32, function: &str) {
        self.emit_log(&format!("STOP {file}:{line} {function}"));
    }

    fn on_show(&mut self, expr: &str, value: &str) {
        self.emit_log(&format!("{expr} = {value}"));
    }

    fn on_locals(&mut self, locals: &[(String, String)]) {
        self.emit_log("LOCALS:");
        for (name, value) in locals {
            self.emit_log(&format!("  {name} = {value}"));
        }
    }

    fn on_step(&mut self, kind: StepKind, file: &str, line: u32, function: &str) {
        let direction = kind.direction();
        self.emit_log(&format!("STEP {direction} -> {file}:{line} {function}"));
    }

    fn on_return_value(&mut self, value: &str) {
        self.emit_log(&format!("RETURN {value}"));
    }

    fn on_resume(&mut self) {
        self.emit_log("RESUME");
    }

    fn on_print(&mut self, text: &str) {
        self.emit(text);
    }

    fn on_info(&mut self, message: &str) {
        self.emit_log(message);
    }

    fn on_error(&mut self, message: &str) {
        self.emit_log(&format!("ERROR {message}"));
    }

    fn on_stack_trace(&mut self, frames: &[String]) {
        self.emit_log("STACK:");
        for frame in frames {
            self.emit_log(&format!("  {frame}"));
        }
    }

    fn on_frame_select(&mut self, index: usize, file: &str, line: u32, function: &str) {
        self.emit_log(&format!("FRAME #{index} {file}:{line} {function}"));
    }

    fn on_args(&mut self, args: &[(String, String)]) {
        self.emit_log("ARGS:");
        for (name, value) in args {
            self.emit_log(&format!("  {name} = {value}"));
        }
    }

    fn on_shell_start(&mut self, command: &str) {
        self.emit_log(&format!("SHELL {command}"));
    }

    fn on_shell_result(&mut self, _command: &str, exit_code: i32, duration_ms: u64) {
        self.emit_log(&format!("SHELL exit={exit_code} duration_ms={duration_ms}"));
    }
}
