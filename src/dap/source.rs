//! DAP source file reference.

use serde::Deserialize;
use serde::Serialize;

/// Identifies a source file in breakpoints and stack frames.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Source {
    pub name: Option<String>,
    pub path: Option<String>,
}
