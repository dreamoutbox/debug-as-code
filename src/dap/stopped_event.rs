//! Payload for DAP `stopped` events.

use serde::Deserialize;

/// Describes why the debuggee stopped execution.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoppedEvent {
    pub reason: String,
    pub thread_id: Option<i64>,
    pub all_threads_stopped: Option<bool>,
    pub description: Option<String>,
    pub text: Option<String>,
}
