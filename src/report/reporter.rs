use crate::backend::StopOutcome;
use crate::script::StepKind;

/// Output sink for debug session events and script output.
pub trait Reporter {
    /// Records that a target debuggee session started.
    fn on_target_start(&mut self, program: &str);

    /// Records that a target debuggee session stopped (gracefully or force-killed).
    fn on_target_stop(&mut self, outcome: StopOutcome);

    /// Records a breakpoint stop event.
    fn on_stop(&mut self, file: &str, line: u32, function: &str);

    /// Records the result of `show(expr)`.
    fn on_show(&mut self, expr: &str, value: &str);

    /// Records the variables printed by `show_locals()`.
    fn on_locals(&mut self, locals: &[(String, String)]);

    /// Records a completed step operation (`step_over`, `step_into`, or `step_out`).
    fn on_step(&mut self, kind: StepKind, file: &str, line: u32, function: &str);

    /// Records a captured return value following `step_out()`.
    fn on_return_value(&mut self, value: &str);

    /// Records a `resume()` action.
    fn on_resume(&mut self);

    /// Records script `print()` output.
    fn on_print(&mut self, text: &str);

    /// Records informational session messages.
    fn on_info(&mut self, message: &str);

    /// Records error messages emitted during execution.
    fn on_error(&mut self, message: &str);

    /// Records a stack trace dump (for example during failure diagnostics).
    fn on_stack_trace(&mut self, frames: &[String]);

    /// Records a frame selection event (`select_frame`).
    fn on_frame_select(&mut self, index: usize, file: &str, line: u32, function: &str);

    /// Records the function arguments printed by `show_args()`.
    fn on_args(&mut self, args: &[(String, String)]);

    /// Records the start of a synchronous `shell(...)` command.
    fn on_shell_start(&mut self, command: &str);

    /// Records the completion metadata of a synchronous `shell(...)` command.
    fn on_shell_result(&mut self, command: &str, exit_code: i32, duration_ms: u64);
}
