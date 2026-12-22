//! DAP variable scope descriptor.

use serde::Deserialize;

/// Represents a scope (such as `Locals` or `Arguments`) for a stack frame.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub name: String,
    pub variables_reference: i64,
    #[serde(default)]
    pub expensive: bool,
}
