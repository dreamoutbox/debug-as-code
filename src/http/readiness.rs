use std::process::Command;
use std::process::Stdio;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use crate::http::HttpError;

const READINESS_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Polls `url` with `curl` until any non-zero HTTP status code is returned or `timeout` expires.
pub fn wait_http(url: &str, timeout: Duration) -> Result<(), HttpError> {
    wait_http_interruptible(url, timeout, None)
}

/// Polls `url` with `curl` until any non-zero HTTP status code is returned, `timeout` expires,
/// or `interrupted` becomes `true`.
pub fn wait_http_interruptible(
    url: &str,
    timeout: Duration,
    interrupted: Option<&AtomicBool>,
) -> Result<(), HttpError> {
    let deadline = Instant::now() + timeout;

    loop {
        if interrupted.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return Err(HttpError::Interrupted);
        }
        if Instant::now() >= deadline {
            return Err(HttpError::Timeout { timeout });
        }

        let output = Command::new("curl")
            .args([
                "-sS",
                "-o",
                "/dev/null",
                "--max-time",
                "1",
                "-w",
                "%{http_code}",
                url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()?;

        if output.status.success() {
            let code_text = String::from_utf8_lossy(&output.stdout);
            if let Ok(code) = code_text.trim().parse::<u16>()
                && code > 0
            {
                return Ok(());
            }
        }

        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(HttpError::Timeout { timeout });
        }
        thread::sleep(remaining.min(READINESS_POLL_INTERVAL));
    }
}
