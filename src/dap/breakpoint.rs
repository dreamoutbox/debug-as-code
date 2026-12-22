//! DAP breakpoint verification result.

use serde::Deserialize;

/// Describes a breakpoint registered by the debug adapter.
#[derive(Debug, Clone, Deserialize)]
pub struct Breakpoint {
    pub id: Option<i64>,
    pub verified: bool,
    pub line: Option<u32>,
    pub message: Option<String>,
}
