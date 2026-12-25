//! Builtin functions registered into the Starlark global scope.

mod breakpoint_builtins;
mod context;
mod env_builtins;
mod expect_builtins;
mod frame_builtins;
mod http_builtins;
mod inspect_builtins;
mod shell_builtins;
mod step_builtins;
mod target_builtins;

pub(crate) use breakpoint_builtins::register_breakpoint_builtins;
pub(crate) use context::host_from_eval;
pub(crate) use env_builtins::register_env_builtins;
pub(crate) use expect_builtins::register_expect_builtins;
pub(crate) use frame_builtins::register_frame_builtins;
pub(crate) use http_builtins::register_http_builtins;
pub(crate) use inspect_builtins::register_inspect_builtins;
pub(crate) use shell_builtins::register_shell_builtins;
pub(crate) use step_builtins::register_step_builtins;
pub(crate) use target_builtins::register_target_builtins;
