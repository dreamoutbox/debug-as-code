//! Safe Unix process signaling via the system `kill` binary (zero `unsafe`).

use std::process::Command;

use crate::backend::BackendError;
use crate::backend::signal_kind::SignalKind;

/// Sends `signal` to `pid` using the system `kill` command.
///
/// Returns `Ok(true)` if the signal was delivered, `Ok(false)` if the process
/// could not be signaled (for example, it had already exited), and `Err(_)`
/// only if spawning `kill` itself failed.
pub(crate) fn send_signal(pid: u32, signal: SignalKind) -> Result<bool, BackendError> {
    let flag = signal.kill_flag();
    let output = Command::new("kill")
        .args([flag, &pid.to_string()])
        .output()?;

    if output.status.success() {
        return Ok(true);
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    tracing::debug!(
        target: "backend.signal",
        pid,
        flag,
        status = ?output.status,
        stderr = %stderr.trim(),
        "kill command did not signal process (likely already exited)"
    );
    Ok(false)
}
