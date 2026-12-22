//! DAP response message type.

use serde::Deserialize;
use serde_json::Value;

/// A response message correlating to a previously sent DAP request.
#[derive(Debug, Clone, Deserialize)]
pub struct DapResponse {
    pub seq: i64,
    pub request_seq: i64,
    pub success: bool,
    pub command: String,
    pub message: Option<String>,
    pub body: Option<Value>,
}
