use crate::script::RecordedAction;

/// Output returned by evaluating a script with [`eval_with_vars`](crate::script::eval_with_vars).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalOutput {
    /// Planned actions recorded during evaluation in order.
    pub actions: Vec<RecordedAction>,
    /// Masked lines emitted by Starlark `print()` calls.
    pub printed: Vec<String>,
}
