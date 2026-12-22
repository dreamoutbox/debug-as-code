use std::io;
use std::path::PathBuf;

use thiserror::Error;

use crate::dap::DapError;
use crate::script::BackendKind;

/// Errors returned by debugger backend adapters and startup routines.
#[derive(Debug, Error)]
pub enum BackendError {
    /// Requested debugger backend is not yet implemented.
    #[error("backend '{0}' is not supported yet")]
    UnsupportedBackend(BackendKind),

    /// Underlying DAP client error.
    #[error(transparent)]
    Dap(#[from] DapError),

    /// Filesystem or process I/O error.
    #[error("backend I/O error: {0}")]
    Io(#[from] io::Error),

    /// Failed to resolve or parse a stop return value.
    #[error("return value not found: {detail}")]
    ReturnValueNotFound { detail: String },

    /// Target executable or working directory is invalid.
    #[error("invalid target path '{}': {reason}", path.display())]
    InvalidTarget { path: PathBuf, reason: String },

    /// Adapter reported no active threads when resuming after startup.
    #[error("debugger reported no active threads")]
    NoActiveThread,
}
