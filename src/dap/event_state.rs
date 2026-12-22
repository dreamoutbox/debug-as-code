//! Internal buffered state for incoming DAP events and stream closure.

use crate::dap::DapError;
use crate::dap::DapEvent;
use std::collections::VecDeque;

/// Describes why the adapter message stream stopped delivering events.
#[derive(Debug, Clone)]
pub(crate) enum StreamCloseReason {
    Disconnected,
    Framing(String),
    Io(String),
}

impl StreamCloseReason {
    /// Converts the close reason into a [`DapError`] for waking waiters.
    pub(crate) fn to_dap_error(&self) -> DapError {
        match self {
            Self::Disconnected => DapError::Disconnected,
            Self::Framing(message) => DapError::Framing(message.clone()),
            Self::Io(message) => DapError::Framing(format!("DAP reader I/O error: {message}")),
        }
    }
}

/// Queue of buffered DAP events plus stream termination state.
#[derive(Debug, Default)]
pub(crate) struct EventState {
    pub(crate) events: VecDeque<DapEvent>,
    pub(crate) close_reason: Option<StreamCloseReason>,
    pub(crate) exited: bool,
}

impl EventState {
    /// Returns the error to report to waiters if the stream has closed.
    pub(crate) fn closed_error(&self) -> Option<DapError> {
        self.close_reason
            .as_ref()
            .map(StreamCloseReason::to_dap_error)
    }
}
