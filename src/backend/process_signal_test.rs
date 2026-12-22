use std::process::Command;
use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

use crate::backend::process_signal;
use crate::backend::signal_kind::SignalKind;

fn wait_for_child_exit(child: &mut std::process::Child, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn sends_terminate_and_kill_signals_and_handles_exited_pid() {
    for signal in [SignalKind::Terminate, SignalKind::Kill] {
        let mut child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("sleep should spawn");
        let pid = child.id();

        let delivered = process_signal::send_signal(pid, signal).expect("send_signal should run");
        assert!(
            delivered,
            "expected {signal:?} to be delivered to pid {pid}"
        );
        assert!(
            wait_for_child_exit(&mut child, Duration::from_secs(2)),
            "expected child to exit after {signal:?}"
        );
        let _ = child.wait(); // Reap terminated child process.

        let after_exit =
            process_signal::send_signal(pid, signal).expect("signaling exited pid should succeed");
        assert!(
            !after_exit,
            "expected Ok(false) when signaling already-exited pid {pid}"
        );
    }
}
