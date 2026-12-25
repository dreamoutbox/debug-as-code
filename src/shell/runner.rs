use std::io;
use std::io::Read;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;
use std::time::Instant;

use crate::shell::ShellError;
use crate::shell::ShellOptions;
use crate::shell::ShellResult;

const POLL_INTERVAL: Duration = Duration::from_millis(10);

type ReaderHandle = JoinHandle<io::Result<Vec<u8>>>;

/// Runs `cmd` synchronously via `sh -c`, enforcing `options.timeout` and `interrupted`.
///
/// Stdout and stderr are drained concurrently on background threads to prevent pipe
/// deadlocks on large outputs. On timeout or interrupt, the child is killed and reaped.
pub fn run_shell_command(
    cmd: &str,
    options: &ShellOptions,
    interrupted: Option<&AtomicBool>,
) -> Result<ShellResult, ShellError> {
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(cmd)
        .current_dir(&options.cwd)
        .envs(&options.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let started_at = Instant::now();
    let mut child = command.spawn()?;

    let stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| ShellError::ChildError("missing piped stdout".to_owned()))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| ShellError::ChildError("missing piped stderr".to_owned()))?;

    let stdout_reader = spawn_pipe_reader(stdout_pipe, "shell-stdout")?;
    let stderr_reader = spawn_pipe_reader(stderr_pipe, "shell-stderr")?;

    let deadline = started_at + options.timeout;
    let status = loop {
        if interrupted.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            kill_and_reap(&mut child);
            let _ = collect_reader(stdout_reader); // Drain pipe after kill.
            let _ = collect_reader(stderr_reader); // Drain pipe after kill.
            return Err(ShellError::Interrupted);
        }

        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(err) => {
                kill_and_reap(&mut child);
                let _ = collect_reader(stdout_reader); // Drain pipe after error.
                let _ = collect_reader(stderr_reader); // Drain pipe after error.
                return Err(ShellError::Io(err));
            }
        }

        if Instant::now() >= deadline {
            kill_and_reap(&mut child);
            let _ = collect_reader(stdout_reader); // Drain pipe after kill.
            let _ = collect_reader(stderr_reader); // Drain pipe after kill.
            return Err(ShellError::Timeout {
                timeout: options.timeout,
            });
        }

        let remaining = deadline.saturating_duration_since(Instant::now());
        thread::sleep(remaining.min(POLL_INTERVAL));
    };

    let elapsed_ms = started_at.elapsed().as_millis();
    let duration_ms = u64::try_from(elapsed_ms).unwrap_or(u64::MAX);
    let stdout_bytes = collect_reader(stdout_reader)?;
    let stderr_bytes = collect_reader(stderr_reader)?;

    Ok(ShellResult {
        exit_code: status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
        duration_ms,
    })
}

fn spawn_pipe_reader<R: Read + Send + 'static>(
    mut pipe: R,
    thread_name: &str,
) -> Result<ReaderHandle, ShellError> {
    let handle = thread::Builder::new()
        .name(thread_name.to_owned())
        .spawn(move || {
            let mut buffer = Vec::new();
            pipe.read_to_end(&mut buffer)?;
            Ok(buffer)
        })?;
    Ok(handle)
}

fn collect_reader(handle: ReaderHandle) -> Result<Vec<u8>, ShellError> {
    let io_result = handle
        .join()
        .map_err(|_| ShellError::ChildError("shell pipe reader thread panicked".to_owned()))?;
    Ok(io_result?)
}

fn kill_and_reap(child: &mut Child) {
    if let Err(err) = child.kill() {
        tracing::debug!(target: "shell", %err, "failed to kill shell child (may have exited)");
    }
    if let Err(err) = child.wait() {
        tracing::debug!(target: "shell", %err, "failed to reap shell child");
    }
}
