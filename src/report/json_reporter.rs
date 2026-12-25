use std::io;
use std::io::Write;

use crate::backend::StopOutcome;
use crate::report::ReportEvent;
use crate::report::ReportVariable;
use crate::report::Reporter;
use crate::script::StepKind;
use crate::vars::Redactor;

/// Newline-delimited JSON (NDJSON) reporter that masks registered secrets before serialization.
pub struct JsonReporter {
    writer: Box<dyn Write + Send>,
    redactor: Redactor,
}

impl JsonReporter {
    /// Creates a `JsonReporter` writing one redacted JSON object per line to `writer`.
    #[must_use]
    pub fn new(writer: Box<dyn Write + Send>, redactor: Redactor) -> Self {
        Self { writer, redactor }
    }

    /// Creates a `JsonReporter` writing redacted NDJSON lines to standard output.
    #[must_use]
    pub fn stdout(redactor: Redactor) -> Self {
        Self::new(Box::new(io::stdout()), redactor)
    }

    /// Redacts every string field in `event` and writes it as a single JSON line.
    pub fn emit_event(&mut self, event: &ReportEvent) {
        let masked = event.redact(&self.redactor);
        let serialized = match serde_json::to_string(&masked) {
            Ok(line) => line,
            Err(err) => {
                tracing::debug!(target: "report", %err, "failed to serialize JSON report event");
                return;
            }
        };
        if let Err(err) = writeln!(self.writer, "{serialized}") {
            tracing::debug!(target: "report", %err, "failed to write JSON report line");
            return;
        }
        if let Err(err) = self.writer.flush() {
            tracing::debug!(target: "report", %err, "failed to flush JSON report writer");
        }
    }
}

impl Reporter for JsonReporter {
    fn on_target_start(&mut self, program: &str) {
        self.emit_event(&ReportEvent::TargetStart {
            program: program.to_owned(),
        });
    }

    fn on_target_stop(&mut self, outcome: StopOutcome) {
        self.emit_event(&ReportEvent::TargetStop {
            killed: outcome.killed(),
            escalated: outcome.escalated(),
        });
    }

    fn on_stop(&mut self, file: &str, line: u32, function: &str) {
        self.emit_event(&ReportEvent::Stop {
            file: file.to_owned(),
            line,
            function: function.to_owned(),
        });
    }

    fn on_show(&mut self, expr: &str, value: &str) {
        self.emit_event(&ReportEvent::Show {
            expr: expr.to_owned(),
            value: value.to_owned(),
        });
    }

    fn on_locals(&mut self, locals: &[(String, String)]) {
        let variables = to_report_variables(locals);
        self.emit_event(&ReportEvent::Locals { variables });
    }

    fn on_step(&mut self, kind: StepKind, file: &str, line: u32, function: &str) {
        self.emit_event(&ReportEvent::Step {
            kind: kind.direction().to_owned(),
            file: file.to_owned(),
            line,
            function: function.to_owned(),
        });
    }

    fn on_return_value(&mut self, value: &str) {
        self.emit_event(&ReportEvent::ReturnValue {
            value: value.to_owned(),
        });
    }

    fn on_resume(&mut self) {
        self.emit_event(&ReportEvent::Resume);
    }

    fn on_print(&mut self, text: &str) {
        self.emit_event(&ReportEvent::Print {
            text: text.to_owned(),
        });
    }

    fn on_info(&mut self, message: &str) {
        self.emit_event(&ReportEvent::Info {
            message: message.to_owned(),
        });
    }

    fn on_error(&mut self, message: &str) {
        self.emit_event(&ReportEvent::Error {
            message: message.to_owned(),
        });
    }

    fn on_stack_trace(&mut self, frames: &[String]) {
        self.emit_event(&ReportEvent::StackTrace {
            frames: frames.to_vec(),
        });
    }

    fn on_frame_select(&mut self, index: usize, file: &str, line: u32, function: &str) {
        self.emit_event(&ReportEvent::Frame {
            index,
            file: file.to_owned(),
            line,
            function: function.to_owned(),
        });
    }

    fn on_args(&mut self, args: &[(String, String)]) {
        let variables = to_report_variables(args);
        self.emit_event(&ReportEvent::Args { variables });
    }

    fn on_shell_start(&mut self, _command: &str) {
        // Emit a single `shell` event upon completion to avoid duplicate NDJSON entries.
    }

    fn on_shell_result(&mut self, command: &str, exit_code: i32, duration_ms: u64) {
        self.emit_event(&ReportEvent::Shell {
            command: command.to_owned(),
            exit_code,
            duration_ms,
        });
    }
}

fn to_report_variables(entries: &[(String, String)]) -> Vec<ReportVariable> {
    entries
        .iter()
        .map(|(name, value)| ReportVariable {
            name: name.clone(),
            value: value.clone(),
        })
        .collect()
}
