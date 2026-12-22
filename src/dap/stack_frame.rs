//! DAP stack frame descriptor.

use crate::dap::Source;
use serde::Deserialize;

/// Represents a single frame in a thread's call stack.
#[derive(Debug, Clone, Deserialize)]
pub struct StackFrame {
    pub id: i64,
    pub name: String,
    pub source: Option<Source>,
    pub line: u32,
    pub column: u32,
}
