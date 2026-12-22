//! Shared target termination, exit waiting, and force-kill helpers for backend adapters.

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use crate::backend::BackendError;
use crate::backend::StopOutcome;
use crate::backend::process_signal;
use crate::backend::signal_kind::SignalKind;
use crate::dap::DapClient;
use crate::dap::DapError;

const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Disconnects cleanly when the debuggee has already emitted an exit or termination event.
pub(crate) fn disconnect_already_exited(client: &mut DapClient) -> StopOutcome {
    disconnect_best_effort(client);
    StopOutcome::Graceful
}

/// Immediately force-kills the debuggee PID (when known), disconnects, and reaps the adapter.
pub(crate) fn force_kill_session(client: &mut DapClient) -> StopOutcome {
    force_kill_debuggee_and_adapter(client);
    StopOutcome::ForceKilled
}

/// Sends `SIGTERM` to the debuggee PID (continuing first if stopped) and waits or escalates.
pub(crate) fn sigterm_and_wait(
    client: &mut DapClient,
    stopped_thread_id: Option<i64>,
    grace_timeout: Duration,
    interrupted: &AtomicBool,
) -> Result<StopOutcome, BackendError> {
    if let Some(thread_id) = stopped_thread_id
        && let Err(err) = client.continue_exec(thread_id)
    {
        tracing::debug!(
            target: "backend.termination",
            thread_id,
            %err,
            "continue before SIGTERM returned error"
        );
    }

    let Some(pid) = client.debuggee_pid() else {
        return Ok(force_kill_session(client));
    };

    process_signal::send_signal(pid, SignalKind::Terminate)?;
    finish_graceful_or_escalate(client, grace_timeout, interrupted)
}

/// Waits for exit events up to `grace_timeout`, escalating to force-kill on timeout or interrupt.
pub(crate) fn finish_graceful_or_escalate(
    client: &mut DapClient,
    grace_timeout: Duration,
    interrupted: &AtomicBool,
) -> Result<StopOutcome, BackendError> {
    let exited = wait_for_exit_interruptible(client, grace_timeout, interrupted)?;
    if exited {
        disconnect_best_effort(client);
        return Ok(StopOutcome::Graceful);
    }

    force_kill_debuggee_and_adapter(client);
    Ok(StopOutcome::ForceKilledAfterTimeout)
}

/// Polls for DAP exit/termination events until `timeout` expires or `interrupted` is set.
pub(crate) fn wait_for_exit_interruptible(
    client: &mut DapClient,
    timeout: Duration,
    interrupted: &AtomicBool,
) -> Result<bool, BackendError> {
    let deadline = Instant::now() + timeout;
    loop {
        if interrupted.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(false);
        }
        let slice = remaining.min(EXIT_POLL_INTERVAL);
        match client.wait_for_exit(slice) {
            Ok(()) | Err(DapError::Disconnected) => return Ok(true),
            Err(DapError::Timeout { .. }) => continue,
            Err(err) => {
                tracing::debug!(
                    target: "backend.termination",
                    %err,
                    "unexpected error while waiting for target exit; escalating"
                );
                return Ok(false);
            }
        }
    }
}

fn force_kill_debuggee_and_adapter(client: &mut DapClient) {
    if let Some(pid) = client.debuggee_pid()
        && let Err(err) = process_signal::send_signal(pid, SignalKind::Kill)
    {
        tracing::debug!(
            target: "backend.termination",
            pid,
            %err,
            "failed to send SIGKILL to debuggee"
        );
    }
    disconnect_best_effort(client);
    client.force_kill_adapter();
}

pub(crate) fn disconnect_best_effort(client: &mut DapClient) {
    if let Err(err) = client.disconnect(true) {
        tracing::debug!(
            target: "backend.termination",
            %err,
            "disconnect during stop returned error"
        );
    }
}
