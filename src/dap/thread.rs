//! DAP thread descriptor.

use serde::Deserialize;

/// Represents a thread reported by the debug adapter.
#[derive(Debug, Clone, Deserialize)]
pub struct Thread {
    pub id: i64,
    pub name: String,
}
