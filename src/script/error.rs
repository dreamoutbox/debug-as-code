use thiserror::Error;

use crate::vars::VarsError;

/// Errors produced while parsing, validating, or stub-evaluating a Starlark script.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ScriptError {
    /// Starlark syntax error or runtime evaluation error (includes `file:line:col`).
    #[error("{0}")]
    Evaluation(String),

    /// Invalid `file:line` breakpoint location specification.
    #[error("invalid breakpoint location '{spec}': {reason}")]
    InvalidLocation { spec: String, reason: String },

    /// Invalid duration string.
    #[error(
        "invalid duration '{spec}': {reason} (expected positive integer with ms, s, or m suffix)"
    )]
    InvalidDuration { spec: String, reason: String },

    /// Unknown debugger backend name.
    #[error("unknown backend '{name}': expected 'lldb' or 'gdb'")]
    UnknownBackend { name: String },

    /// Invalid argument passed to a script builtin.
    #[error("{builtin}(): {message}")]
    InvalidArgument {
        builtin: &'static str,
        message: String,
    },

    /// Environment variable resolution error.
    #[error(transparent)]
    Vars(#[from] VarsError),

    /// Debugger backend, DAP transport, or runtime infrastructure error.
    #[error("{0}")]
    Infra(String),
}
