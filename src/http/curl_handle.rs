use std::io;
use std::io::Read;
use std::process;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;
use std::time::Instant;

use crate::http::CurlResponse;
use crate::http::HttpError;

const POLL_INTERVAL: Duration = Duration::from_millis(10);

static SENTINEL_COUNTER: AtomicU64 = AtomicU64::new(0);

type ReaderHandle = JoinHandle<io::Result<Vec<u8>>>;

struct CurlInner {
    sentinel: String,
    started_at: Instant,
    child: Mutex<Option<Child>>,
    stdout_reader: Mutex<Option<ReaderHandle>>,
    stderr_reader: Mutex<Option<ReaderHandle>>,
    completed: Mutex<Option<CurlResponse>>,
}

impl Drop for CurlInner {
    fn drop(&mut self) {
        kill_child_slot(&self.child);
    }
}

/// Handle to a background `curl` child process.
///
/// Cloning `CurlHandle` shares the underlying process handle, so the process is only
/// terminated when explicitly killed or when the last clone is dropped.
#[derive(Clone)]
pub struct CurlHandle {
    inner: Arc<CurlInner>,
}

impl std::fmt::Debug for CurlHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CurlHandle")
            .field("sentinel", &self.inner.sentinel)
            .finish()
    }
}

impl CurlHandle {
    /// Spawns system `curl` directly with `args` (no shell interpolation).
    ///
    /// Prepends `-sS` and appends `-w "\n<sentinel>%{http_code}\n"` so the HTTP status
    /// code can be separated reliably from the response body.
    pub fn spawn(args: &[String]) -> Result<Self, HttpError> {
        let sentinel = next_sentinel();
        let write_out = format!("\n{sentinel}%{{http_code}}\n");

        let mut command = Command::new("curl");
        command
            .arg("-sS")
            .args(args)
            .arg("-w")
            .arg(&write_out)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let started_at = Instant::now();
        let mut child = command.spawn()?;

        let stdout_pipe = child
            .stdout
            .take()
            .ok_or_else(|| HttpError::ChildError("missing piped stdout".to_owned()))?;
        let stderr_pipe = child
            .stderr
            .take()
            .ok_or_else(|| HttpError::ChildError("missing piped stderr".to_owned()))?;

        let stdout_reader = spawn_pipe_reader(stdout_pipe, "curl-stdout")?;
        let stderr_reader = spawn_pipe_reader(stderr_pipe, "curl-stderr")?;

        Ok(Self {
            inner: Arc::new(CurlInner {
                sentinel,
                started_at,
                child: Mutex::new(Some(child)),
                stdout_reader: Mutex::new(Some(stdout_reader)),
                stderr_reader: Mutex::new(Some(stderr_reader)),
                completed: Mutex::new(None),
            }),
        })
    }

    /// Waits for `curl` to exit up to `timeout`, killing the child if the timeout expires.
    ///
    /// Subsequent calls after a successful completion return a cached copy of the response.
    pub fn wait(&self, timeout: Duration) -> Result<CurlResponse, HttpError> {
        self.wait_interruptible(timeout, None)
    }

    /// Waits for `curl` to exit up to `timeout`, aborting early and killing the child if
    /// `interrupted` becomes `true`.
    pub fn wait_interruptible(
        &self,
        timeout: Duration,
        interrupted: Option<&AtomicBool>,
    ) -> Result<CurlResponse, HttpError> {
        if let Some(cached) = self.cached_response()? {
            return Ok(cached);
        }

        let deadline = Instant::now() + timeout;
        let exit_status = loop {
            if interrupted.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                self.kill();
                let _ = self.collect_reader(&self.inner.stdout_reader); // Drain pipe after kill.
                let _ = self.collect_reader(&self.inner.stderr_reader); // Drain pipe after kill.
                return Err(HttpError::Interrupted);
            }
            if let Some(status) = self.try_reap()? {
                break status;
            }
            if Instant::now() >= deadline {
                self.kill();
                let _ = self.collect_reader(&self.inner.stdout_reader); // Drain pipe after kill.
                let _ = self.collect_reader(&self.inner.stderr_reader); // Drain pipe after kill.
                return Err(HttpError::Timeout { timeout });
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            thread::sleep(remaining.min(POLL_INTERVAL));
        };

        let elapsed_ms = self.inner.started_at.elapsed().as_millis();
        let duration_ms = u64::try_from(elapsed_ms).unwrap_or(u64::MAX);

        let stdout_bytes = self.collect_reader(&self.inner.stdout_reader)?;
        let stderr_bytes = self.collect_reader(&self.inner.stderr_reader)?;

        if !exit_status.success() {
            let stderr = String::from_utf8_lossy(&stderr_bytes).trim().to_owned();
            return Err(HttpError::CurlFailed {
                status: exit_status.code(),
                stderr,
            });
        }

        let (status, body) = parse_curl_output(&stdout_bytes, &self.inner.sentinel)?;
        let response = CurlResponse {
            status,
            body,
            duration_ms,
        };

        let mut completed = self
            .inner
            .completed
            .lock()
            .map_err(|_| HttpError::ChildError("curl completion mutex poisoned".to_owned()))?;
        // Clone stores the cached response so repeated wait() calls return the same result.
        *completed = Some(response.clone());
        Ok(response)
    }

    /// Terminates and reaps the `curl` child process if it is still running.
    pub fn kill(&self) {
        kill_child_slot(&self.inner.child);
    }

    fn cached_response(&self) -> Result<Option<CurlResponse>, HttpError> {
        let completed = self
            .inner
            .completed
            .lock()
            .map_err(|_| HttpError::ChildError("curl completion mutex poisoned".to_owned()))?;
        // Clone returns an owned copy of the cached response without holding the lock.
        Ok(completed.clone())
    }

    fn try_reap(&self) -> Result<Option<process::ExitStatus>, HttpError> {
        let mut slot = self
            .inner
            .child
            .lock()
            .map_err(|_| HttpError::ChildError("curl child mutex poisoned".to_owned()))?;
        let Some(child) = slot.as_mut() else {
            return Err(HttpError::AlreadyWaited);
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                slot.take();
                Ok(Some(status))
            }
            Ok(None) => Ok(None),
            Err(err) => {
                slot.take();
                Err(HttpError::Io(err))
            }
        }
    }

    fn collect_reader(&self, slot: &Mutex<Option<ReaderHandle>>) -> Result<Vec<u8>, HttpError> {
        let handle = slot
            .lock()
            .map_err(|_| HttpError::ChildError("curl reader mutex poisoned".to_owned()))?
            .take();
        let Some(handle) = handle else {
            return Ok(Vec::new());
        };
        let io_result = handle
            .join()
            .map_err(|_| HttpError::ChildError("curl pipe reader thread panicked".to_owned()))?;
        Ok(io_result?)
    }
}

/// Separates the HTTP response body and numeric status code from `curl -w` stdout bytes.
///
/// Expects `curl` to have been invoked with `-w "\n<sentinel>%{http_code}\n"`.
pub fn parse_curl_output(raw: &[u8], sentinel: &str) -> Result<(u16, String), HttpError> {
    let text = String::from_utf8_lossy(raw);
    let Some(idx) = text.rfind(sentinel) else {
        return Err(HttpError::InvalidStatus { raw: String::new() });
    };

    let body_raw = &text[..idx];
    let body = body_raw.strip_suffix('\n').unwrap_or(body_raw);

    let code_raw = text[idx + sentinel.len()..].trim();
    let status = code_raw
        .parse::<u16>()
        .map_err(|_| HttpError::InvalidStatus {
            raw: code_raw.to_owned(),
        })?;
    if status == 0 {
        return Err(HttpError::InvalidStatus {
            raw: code_raw.to_owned(),
        });
    }
    Ok((status, body.to_owned()))
}

fn next_sentinel() -> String {
    let seq = SENTINEL_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("__DBAC_HTTP_STATUS_{}_{seq}__", process::id())
}

fn spawn_pipe_reader<R: Read + Send + 'static>(
    mut pipe: R,
    thread_name: &str,
) -> Result<ReaderHandle, HttpError> {
    let handle = thread::Builder::new()
        .name(thread_name.to_owned())
        .spawn(move || {
            let mut buffer = Vec::new();
            pipe.read_to_end(&mut buffer)?;
            Ok(buffer)
        })?;
    Ok(handle)
}

fn kill_child_slot(slot: &Mutex<Option<Child>>) {
    let Ok(mut guard) = slot.lock() else {
        tracing::warn!(target: "http", "curl child mutex poisoned during kill");
        return;
    };
    let Some(mut child) = guard.take() else {
        return;
    };
    if let Err(err) = child.kill() {
        tracing::debug!(target: "http", %err, "failed to kill curl process (may have exited)");
    }
    if let Err(err) = child.wait() {
        tracing::debug!(target: "http", %err, "failed to reap curl process");
    }
}
