//! Typed payload for the DAP `process` event.

use serde::Deserialize;

/// Payload carried by a DAP `process` event.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessEvent {
    pub name: String,
    pub system_process_id: Option<u32>,
    pub is_local_process: Option<bool>,
    pub start_method: Option<String>,
}
