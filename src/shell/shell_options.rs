use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

/// Execution options for [`crate::shell::run_shell_command`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellOptions {
    /// Working directory for the spawned shell process.
    pub cwd: PathBuf,
    /// Additional environment variables merged onto the inherited environment.
    pub env: BTreeMap<String, String>,
    /// Maximum wall-clock duration before killing the process.
    pub timeout: Duration,
}
