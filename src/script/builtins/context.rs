use starlark::eval::Evaluator;

use crate::script::ScriptError;
use crate::script::ScriptHost;

/// Extracts the [`ScriptHost`] stored in `eval.extra`.
pub(crate) fn host_from_eval<'a>(
    eval: &'a Evaluator<'_, '_, '_>,
) -> Result<&'a ScriptHost, ScriptError> {
    eval.extra
        .and_then(|extra| extra.downcast_ref::<ScriptHost>())
        .ok_or_else(|| {
            ScriptError::Evaluation("missing ScriptHost in evaluator context".to_owned())
        })
}

/// Validates that a string argument is non-empty after trimming whitespace.
pub(crate) fn require_non_empty<'a>(
    builtin: &'static str,
    arg_name: &str,
    value: &'a str,
) -> Result<&'a str, ScriptError> {
    if value.trim().is_empty() {
        return Err(ScriptError::InvalidArgument {
            builtin,
            message: format!("{arg_name} must not be empty"),
        });
    }
    Ok(value)
}
