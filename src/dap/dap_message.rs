//! Incoming DAP protocol message envelope.

use crate::dap::DapEvent;
use crate::dap::DapResponse;
use crate::dap::DapReverseRequest;
use serde::Deserialize;

/// Any protocol message received from a DAP adapter.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DapMessage {
    Response(DapResponse),
    Event(DapEvent),
    Request(DapReverseRequest),
}
