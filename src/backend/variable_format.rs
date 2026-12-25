use crate::dap::DapClient;
use crate::dap::DapError;
use crate::dap::Variable;

/// Maximum recursive expansion depth for compound DAP variables without a flat value string.
pub(crate) const MAX_EXPAND_DEPTH: usize = 2;

/// Formats a DAP [`Variable`], recursively expanding children when `value` is empty.
///
/// Expansion stops at [`MAX_EXPAND_DEPTH`] to avoid walking deep or cyclic object graphs.
pub(crate) fn format_variable_value(
    client: &mut DapClient,
    variable: &Variable,
    depth: usize,
) -> Result<String, DapError> {
    if !variable.value.is_empty() {
        return Ok(variable.value.clone());
    }
    if variable.variables_reference == 0 {
        return Ok(String::new());
    }
    if depth >= MAX_EXPAND_DEPTH {
        return Ok("<...>".to_owned());
    }
    let children = client.variables(variable.variables_reference)?;
    format_children(client, &children, depth)
}

/// Formats a slice of child DAP [`Variable`] values as `{name: value, ...}`.
pub(crate) fn format_children(
    client: &mut DapClient,
    children: &[Variable],
    depth: usize,
) -> Result<String, DapError> {
    if children.is_empty() {
        return Ok("{}".to_owned());
    }
    let mut parts = Vec::with_capacity(children.len());
    for child in children {
        let value = format_variable_value(client, child, depth + 1)?;
        parts.push(format!("{}: {value}", child.name));
    }
    Ok(format!("{{{}}}", parts.join(", ")))
}

/// Formats a slice of DAP [`Variable`] entries as `(name, formatted_value)` pairs.
pub(crate) fn format_variable_pairs(
    client: &mut DapClient,
    variables: &[Variable],
) -> Result<Vec<(String, String)>, DapError> {
    let mut entries = Vec::with_capacity(variables.len());
    for variable in variables {
        let formatted = format_variable_value(client, variable, 0)?;
        entries.push((variable.name.clone(), formatted));
    }
    Ok(entries)
}
