use std::io;
use std::time::Duration;

use thiserror::Error;

/// Errors produced when spawning, waiting on, or polling `curl`.
#[derive(Debug, Error)]
pub enum HttpError {
    /// Failed to spawn or communicate with the `curl` process.
    #[error("curl I/O error: {0}")]
    Io(#[from] io::Error),

    /// The `curl` process exited with a non-zero status.
    #[error("curl failed (exit {status:?}): {stderr}")]
    CurlFailed { status: Option<i32>, stderr: String },

    /// Waiting for `curl` or HTTP readiness exceeded the timeout.
    #[error("HTTP operation timed out after {timeout:?}")]
    Timeout { timeout: Duration },

    /// Waiting for `curl` or HTTP readiness was interrupted by Ctrl-C.
    #[error("interrupted by Ctrl-C")]
    Interrupted,

    /// Could not parse the HTTP status code reported by `curl`.
    #[error("invalid HTTP status code from curl: '{raw}'")]
    InvalidStatus { raw: String },

    /// `wait()` was called on a handle that has already finished without a cached response.
    #[error("curl request handle has already been waited on or killed")]
    AlreadyWaited,

    /// Internal child process monitoring failure.
    #[error("curl child process error: {0}")]
    ChildError(String),
}
