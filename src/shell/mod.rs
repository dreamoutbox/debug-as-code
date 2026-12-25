//! Synchronous, interruptible shell command execution (`sh -c`).

mod error;
mod runner;
mod shell_options;
mod shell_result;

#[cfg(test)]
mod runner_test;

pub use error::ShellError;
pub use runner::run_shell_command;
pub use shell_options::ShellOptions;
pub use shell_result::ShellResult;
