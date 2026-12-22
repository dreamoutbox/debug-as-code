//! Payload for DAP `exited` events.

use serde::Deserialize;

/// Reports the exit code of a terminated debuggee process.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitedEvent {
    pub exit_code: i64,
}
