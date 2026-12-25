use serde::Serialize;

use crate::report::ReportVariable;
use crate::vars::Redactor;

/// Structured session event serialized by [`crate::report::JsonReporter`] as one NDJSON line.
///
/// Every variant carries an `"event"` discriminator tag in `snake_case`:
/// `target_start`, `target_stop`, `stop`, `show`, `locals`, `step`, `return_value`,
/// `resume`, `print`, `info`, `error`, `stack_trace`, `frame`, `args`, `shell`, or
/// `action` (used in `--check` mode).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ReportEvent {
    TargetStart {
        program: String,
    },
    TargetStop {
        killed: bool,
        escalated: bool,
    },
    Stop {
        file: String,
        line: u32,
        function: String,
    },
    Show {
        expr: String,
        value: String,
    },
    Locals {
        variables: Vec<ReportVariable>,
    },
    Step {
        kind: String,
        file: String,
        line: u32,
        function: String,
    },
    ReturnValue {
        value: String,
    },
    Resume,
    Print {
        text: String,
    },
    Info {
        message: String,
    },
    Error {
        message: String,
    },
    StackTrace {
        frames: Vec<String>,
    },
    Frame {
        index: usize,
        file: String,
        line: u32,
        function: String,
    },
    Args {
        variables: Vec<ReportVariable>,
    },
    Shell {
        command: String,
        exit_code: i32,
        duration_ms: u64,
    },
    Action {
        action: String,
    },
}

impl ReportEvent {
    /// Returns a copy of this event with every string field masked through `redactor`.
    #[must_use]
    pub fn redact(&self, redactor: &Redactor) -> Self {
        match self {
            Self::TargetStart { program } => Self::TargetStart {
                program: redactor.redact(program),
            },
            Self::TargetStop { killed, escalated } => Self::TargetStop {
                killed: *killed,
                escalated: *escalated,
            },
            Self::Stop {
                file,
                line,
                function,
            } => Self::Stop {
                file: redactor.redact(file),
                line: *line,
                function: redactor.redact(function),
            },
            Self::Show { expr, value } => Self::Show {
                expr: redactor.redact(expr),
                value: redactor.redact(value),
            },
            Self::Locals { variables } => Self::Locals {
                variables: redact_variables(variables, redactor),
            },
            Self::Step {
                kind,
                file,
                line,
                function,
            } => Self::Step {
                kind: redactor.redact(kind),
                file: redactor.redact(file),
                line: *line,
                function: redactor.redact(function),
            },
            Self::ReturnValue { value } => Self::ReturnValue {
                value: redactor.redact(value),
            },
            Self::Resume => Self::Resume,
            Self::Print { text } => Self::Print {
                text: redactor.redact(text),
            },
            Self::Info { message } => Self::Info {
                message: redactor.redact(message),
            },
            Self::Error { message } => Self::Error {
                message: redactor.redact(message),
            },
            Self::StackTrace { frames } => Self::StackTrace {
                frames: frames.iter().map(|frame| redactor.redact(frame)).collect(),
            },
            Self::Frame {
                index,
                file,
                line,
                function,
            } => Self::Frame {
                index: *index,
                file: redactor.redact(file),
                line: *line,
                function: redactor.redact(function),
            },
            Self::Args { variables } => Self::Args {
                variables: redact_variables(variables, redactor),
            },
            Self::Shell {
                command,
                exit_code,
                duration_ms,
            } => Self::Shell {
                command: redactor.redact(command),
                exit_code: *exit_code,
                duration_ms: *duration_ms,
            },
            Self::Action { action } => Self::Action {
                action: redactor.redact(action),
            },
        }
    }
}

fn redact_variables(variables: &[ReportVariable], redactor: &Redactor) -> Vec<ReportVariable> {
    variables
        .iter()
        .map(|var| ReportVariable {
            name: redactor.redact(&var.name),
            value: redactor.redact(&var.value),
        })
        .collect()
}
