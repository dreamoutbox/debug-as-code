use std::io;
use std::time::Duration;

use thiserror::Error;

use crate::backend::BackendError;
use crate::dap::DapError;
use crate::http::HttpError;
use crate::shell::ShellError;

/// Errors returned by the live debug session engine.
#[derive(Debug, Error)]
pub enum EngineError {
    /// Backend configuration or adapter startup error.
    #[error(transparent)]
    Backend(#[from] BackendError),

    /// Underlying DAP client error.
    #[error(transparent)]
    Dap(#[from] DapError),

    /// HTTP / `curl` execution error.
    #[error(transparent)]
    Http(#[from] HttpError),

    /// Shell command execution error.
    #[error(transparent)]
    Shell(#[from] ShellError),

    /// Filesystem or process I/O error.
    #[error("engine I/O error: {0}")]
    Io(#[from] io::Error),

    /// `start()` was invoked before `target(...)`.
    #[error("target() must be called before start()")]
    TargetNotSet,

    /// Operation requires a live debug session started via `start()`.
    #[error("debug session is not running; call start() first")]
    SessionNotRunning,

    /// `start()` was called while a session is already active.
    #[error("debug session is already running")]
    SessionAlreadyRunning,

    /// Inspection, stepping, or resume requires the debuggee to be stopped.
    #[error("debuggee is not currently stopped; call wait_break() first")]
    NotStopped,

    /// Adapter reported no active threads.
    #[error("debugger reported no active threads")]
    NoActiveThread,

    /// Adapter returned an empty stack trace for the stopped thread.
    #[error("debugger returned no stack frames for thread {thread_id}")]
    NoStackFrame { thread_id: i64 },

    /// Requested stack frame index is outside the available stack depth.
    #[error("frame index {index} out of range (stack has {total} frames)")]
    InvalidFrameIndex { index: usize, total: usize },

    /// Timed out waiting for a specific breakpoint location.
    #[error("timed out waiting for breakpoint '{location}' after {timeout:?}")]
    BreakpointTimeout { location: String, timeout: Duration },

    /// Session execution was interrupted by Ctrl-C.
    #[error("interrupted by Ctrl-C")]
    Interrupted,
}
