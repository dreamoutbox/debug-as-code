//! Payload for DAP `output` events.

use serde::Deserialize;

/// Output text emitted by the debug adapter or debuggee.
#[derive(Debug, Clone, Deserialize)]
pub struct OutputEvent {
    pub category: Option<String>,
    pub output: String,
}
