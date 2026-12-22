//! Error type for DAP transport, protocol, and session operations.

use std::io;
use std::time::Duration;
use thiserror::Error;

/// Errors returned by the DAP client and transport layer.
#[derive(Debug, Error)]
pub enum DapError {
    #[error("DAP I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("DAP framing error: {0}")]
    Framing(String),

    #[error("DAP JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("DAP adapter error for '{command}': {message}")]
    AdapterError { command: String, message: String },

    #[error("timed out waiting for {what} after {duration:?}")]
    Timeout { what: String, duration: Duration },

    #[error("DAP adapter exited or disconnected unexpectedly")]
    Disconnected,

    #[error("DAP internal channel closed")]
    ChannelClosed,

    #[error("DAP debuggee stopped unexpectedly: {reason}")]
    UnexpectedExit { reason: String },
}
