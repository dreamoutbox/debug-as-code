use std::io;
use std::time::Duration;

use thiserror::Error;

/// Errors produced when spawning, waiting on, or checking a shell command.
#[derive(Debug, Error)]
pub enum ShellError {
    /// Failed to spawn or communicate with the shell process.
    #[error("shell I/O error: {0}")]
    Io(#[from] io::Error),

    /// Command execution exceeded the configured timeout.
    #[error("shell command timed out after {timeout:?}")]
    Timeout { timeout: Duration },

    /// Command execution was interrupted by Ctrl-C.
    #[error("interrupted by Ctrl-C")]
    Interrupted,

    /// Command exited with a non-zero status when `check = True`.
    #[error("shell command exited with status {exit_code}: {stderr}")]
    NonZeroExit { exit_code: i32, stderr: String },

    /// Internal child process monitoring failure.
    #[error("shell child process error: {0}")]
    ChildError(String),
}
