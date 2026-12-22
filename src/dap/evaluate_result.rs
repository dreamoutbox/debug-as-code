//! DAP expression evaluation result.

use serde::Deserialize;

/// Result returned by a DAP `evaluate` request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluateResult {
    pub result: String,
    #[serde(rename = "type")]
    pub var_type: Option<String>,
    #[serde(default)]
    pub variables_reference: i64,
}
