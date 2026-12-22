//! Incoming reverse request sent from a DAP adapter to the client.

use serde::Deserialize;
use serde_json::Value;

/// A request initiated by the debug adapter (for example `runInTerminal`).
#[derive(Debug, Clone, Deserialize)]
pub struct DapReverseRequest {
    pub seq: i64,
    pub command: String,
    pub arguments: Option<Value>,
}
