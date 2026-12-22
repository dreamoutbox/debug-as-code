//! Generic DAP event message type.

use serde::Deserialize;
use serde_json::Value;

/// An asynchronous event emitted by a DAP adapter.
#[derive(Debug, Clone, Deserialize)]
pub struct DapEvent {
    pub seq: i64,
    pub event: String,
    pub body: Option<Value>,
}
