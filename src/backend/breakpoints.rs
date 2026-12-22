use std::collections::BTreeMap;

use crate::backend::BackendError;
use crate::backend::ResolvedTarget;
use crate::backend::rustc_info;
use crate::dap::DapClient;
use crate::script::BreakLocation;

/// Registers source-line breakpoints (grouped by resolved path) and function breakpoints.
pub(crate) fn register_breakpoints(
    client: &mut DapClient,
    spec: &ResolvedTarget,
    breakpoints: &[BreakLocation],
    log_target: &str,
) -> Result<(), BackendError> {
    let mut file_breakpoints: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut function_breakpoints: Vec<String> = Vec::new();

    for location in breakpoints {
        match location {
            BreakLocation::FileLine { file, line } => {
                let resolved = rustc_info::resolve_path(&spec.cwd, file);
                let key = resolved.to_string_lossy().into_owned();
                let lines = file_breakpoints.entry(key).or_default();
                if !lines.contains(line) {
                    lines.push(*line);
                }
            }
            BreakLocation::Function(name) => {
                if !function_breakpoints.contains(name) {
                    function_breakpoints.push(name.clone());
                }
            }
        }
    }

    for (file_path, lines) in &file_breakpoints {
        let results = client.set_breakpoints(file_path, lines)?;
        for bp in &results {
            tracing::debug!(
                target: "backend.breakpoints",
                adapter = log_target,
                file = %file_path,
                verified = bp.verified,
                line = ?bp.line,
                "registered source breakpoint"
            );
        }
    }

    if !function_breakpoints.is_empty() {
        let results = client.set_function_breakpoints(&function_breakpoints)?;
        for bp in &results {
            tracing::debug!(
                target: "backend.breakpoints",
                adapter = log_target,
                verified = bp.verified,
                line = ?bp.line,
                "registered function breakpoint"
            );
        }
    }

    Ok(())
}
