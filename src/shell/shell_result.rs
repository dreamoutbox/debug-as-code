/// Captured outcome of a completed shell command invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellResult {
    /// Process exit code (`-1` if terminated by signal without a numeric code).
    pub exit_code: i32,
    /// Captured standard output decoded as lossy UTF-8.
    pub stdout: String,
    /// Captured standard error decoded as lossy UTF-8.
    pub stderr: String,
    /// Elapsed wall-clock duration in milliseconds from spawn to exit.
    pub duration_ms: u64,
}
