//! Typed, backend-agnostic Debug Adapter Protocol client over stdio.

use crate::dap::Breakpoint;
use crate::dap::DapError;
use crate::dap::DapEvent;
use crate::dap::DapMessage;
use crate::dap::DapOptions;
use crate::dap::DapResponse;
use crate::dap::DapReverseRequest;
use crate::dap::EvaluateResult;
use crate::dap::OutputEvent;
use crate::dap::ProcessEvent;
use crate::dap::RedactorFn;
use crate::dap::Scope;
use crate::dap::StackFrame;
use crate::dap::StoppedEvent;
use crate::dap::Thread;
use crate::dap::TrafficDirection;
use crate::dap::TrafficSinkFn;
use crate::dap::Variable;
use crate::dap::event_hub::EventHub;
use crate::dap::event_state::StreamCloseReason;
use crate::dap::transport;
use serde::de::DeserializeOwned;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::Sender;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

type PendingMap = Arc<Mutex<HashMap<i64, Sender<Result<DapResponse, DapError>>>>>;
type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

const CLIENT_ID: &str = "dbac";
const EVENT_INITIALIZED: &str = "initialized";
const EVENT_PROCESS: &str = "process";
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// Connects to a DAP adapter over stdio and exposes typed request/event methods.
pub struct DapClient {
    writer: SharedWriter,
    next_seq: Arc<AtomicI64>,
    pending: PendingMap,
    event_hub: Arc<EventHub>,
    debuggee_pid: Arc<AtomicU32>,
    supports_terminate_request: bool,
    options: DapOptions,
    redactor: RedactorFn,
    _reader_thread: Option<JoinHandle<()>>,
    _stderr_thread: Option<JoinHandle<()>>,
    child: Option<Child>,
}

impl DapClient {
    /// Creates a client backed by arbitrary readable/writable streams.
    ///
    /// Useful for in-memory fake adapters in tests without spawning a subprocess.
    pub fn from_stdio<R, W>(reader: R, writer: W, options: DapOptions) -> Self
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
    {
        Self::with_streams(reader, writer, options, None, None)
    }

    /// Spawns a debug adapter subprocess with piped stdio and starts the reader loop.
    ///
    /// Stderr output is drained on a background thread and logged via `tracing::debug!`
    /// after secret redaction.
    pub fn spawn(
        program: &str,
        args: &[String],
        env: &[(String, String)],
        options: DapOptions,
    ) -> Result<Self, DapError> {
        let mut child = Command::new(program)
            .args(args)
            .envs(env.iter().map(|(key, val)| (key.as_str(), val.as_str())))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| DapError::Framing("failed to capture adapter stdin".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| DapError::Framing("failed to capture adapter stdout".to_string()))?;
        let stderr = child.stderr.take();

        let redactor = options.resolved_redactor();
        let stderr_thread = stderr.map(|stream| spawn_stderr_drain(stream, redactor));

        Ok(Self::with_streams(
            stdout,
            stdin,
            options,
            Some(child),
            stderr_thread,
        ))
    }

    fn with_streams<R, W>(
        reader: R,
        writer: W,
        options: DapOptions,
        child: Option<Child>,
        stderr_thread: Option<JoinHandle<()>>,
    ) -> Self
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
    {
        let writer: SharedWriter = Arc::new(Mutex::new(Box::new(writer)));
        let next_seq = Arc::new(AtomicI64::new(1));
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let event_hub = Arc::new(EventHub::new());
        let debuggee_pid = Arc::new(AtomicU32::new(0));
        let redactor = options.resolved_redactor();

        let reader_thread = spawn_reader_loop(
            reader,
            Arc::clone(&writer),
            Arc::clone(&next_seq),
            Arc::clone(&pending),
            Arc::clone(&event_hub),
            Arc::clone(&debuggee_pid),
            Arc::clone(&redactor),
            options.verbose,
            options.traffic_sink.as_ref().map(Arc::clone),
        );

        Self {
            writer,
            next_seq,
            pending,
            event_hub,
            debuggee_pid,
            supports_terminate_request: false,
            options,
            redactor,
            _reader_thread: Some(reader_thread),
            _stderr_thread: stderr_thread,
            child,
        }
    }

    /// Sends DAP `initialize` and returns the adapter capabilities body.
    pub fn initialize(&mut self, adapter_id: &str) -> Result<Value, DapError> {
        let args = json!({
            "clientID": CLIENT_ID,
            "adapterID": adapter_id,
            "pathFormat": "path",
            "linesStartAt1": true,
            "columnsStartAt1": true,
            "supportsVariableType": true,
        });
        let response = self.send_request("initialize", Some(args))?;
        let body = response.body.unwrap_or(Value::Null);
        self.supports_terminate_request = body
            .get("supportsTerminateRequest")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok(body)
    }

    /// Sends DAP `launch` with backend-specific launch arguments.
    pub fn launch(&mut self, args: Value) -> Result<(), DapError> {
        self.send_request("launch", Some(args))?;
        Ok(())
    }

    /// Replaces source-line breakpoints for `source_path`.
    pub fn set_breakpoints(
        &mut self,
        source_path: &str,
        lines: &[u32],
    ) -> Result<Vec<Breakpoint>, DapError> {
        let entries: Vec<Value> = lines.iter().map(|&line| json!({ "line": line })).collect();
        let args = json!({
            "source": { "path": source_path },
            "breakpoints": entries,
        });
        let response = self.send_request("setBreakpoints", Some(args))?;
        parse_body_array(response, "breakpoints")
    }

    /// Replaces function breakpoints with `names`.
    pub fn set_function_breakpoints(
        &mut self,
        names: &[String],
    ) -> Result<Vec<Breakpoint>, DapError> {
        let entries: Vec<Value> = names.iter().map(|name| json!({ "name": name })).collect();
        let args = json!({ "breakpoints": entries });
        let response = self.send_request("setFunctionBreakpoints", Some(args))?;
        parse_body_array(response, "breakpoints")
    }

    /// Signals to the adapter that initial breakpoint configuration is complete.
    pub fn configuration_done(&mut self) -> Result<(), DapError> {
        self.send_request("configurationDone", None)?;
        Ok(())
    }

    /// Retrieves all active threads reported by the adapter.
    pub fn threads(&mut self) -> Result<Vec<Thread>, DapError> {
        let response = self.send_request("threads", None)?;
        parse_body_array(response, "threads")
    }

    /// Retrieves stack frames for `thread_id`.
    pub fn stack_trace(
        &mut self,
        thread_id: i64,
        start_frame: Option<u32>,
        levels: Option<u32>,
    ) -> Result<Vec<StackFrame>, DapError> {
        let mut args = Map::new();
        args.insert("threadId".to_string(), json!(thread_id));
        if let Some(start) = start_frame {
            args.insert("startFrame".to_string(), json!(start));
        }
        if let Some(count) = levels {
            args.insert("levels".to_string(), json!(count));
        }
        let response = self.send_request("stackTrace", Some(Value::Object(args)))?;
        parse_body_array(response, "stackFrames")
    }

    /// Retrieves variable scopes for `frame_id`.
    pub fn scopes(&mut self, frame_id: i64) -> Result<Vec<Scope>, DapError> {
        let args = json!({ "frameId": frame_id });
        let response = self.send_request("scopes", Some(args))?;
        parse_body_array(response, "scopes")
    }

    /// Retrieves variables belonging to `variables_reference`.
    pub fn variables(&mut self, variables_reference: i64) -> Result<Vec<Variable>, DapError> {
        let args = json!({ "variablesReference": variables_reference });
        let response = self.send_request("variables", Some(args))?;
        parse_body_array(response, "variables")
    }

    /// Evaluates `expression` in the given `context` (for example `"watch"` or `"repl"`).
    pub fn evaluate(
        &mut self,
        expression: &str,
        frame_id: Option<i64>,
        context: &str,
    ) -> Result<EvaluateResult, DapError> {
        let mut args = Map::new();
        args.insert("expression".to_string(), json!(expression));
        args.insert("context".to_string(), json!(context));
        if let Some(id) = frame_id {
            args.insert("frameId".to_string(), json!(id));
        }
        let response = self.send_request("evaluate", Some(Value::Object(args)))?;
        let body = response.body.unwrap_or(Value::Null);
        Ok(serde_json::from_value(body)?)
    }

    /// Steps over the current line on `thread_id`.
    pub fn next(&mut self, thread_id: i64) -> Result<(), DapError> {
        self.send_request("next", Some(json!({ "threadId": thread_id })))?;
        Ok(())
    }

    /// Steps into a call on `thread_id`.
    pub fn step_in(&mut self, thread_id: i64) -> Result<(), DapError> {
        self.send_request("stepIn", Some(json!({ "threadId": thread_id })))?;
        Ok(())
    }

    /// Steps out of the current frame on `thread_id`.
    pub fn step_out(&mut self, thread_id: i64) -> Result<(), DapError> {
        self.send_request("stepOut", Some(json!({ "threadId": thread_id })))?;
        Ok(())
    }

    /// Continues execution on `thread_id`.
    pub fn continue_exec(&mut self, thread_id: i64) -> Result<(), DapError> {
        self.send_request("continue", Some(json!({ "threadId": thread_id })))?;
        Ok(())
    }

    /// Returns the OS process ID of the launched debuggee, if reported by a `process` event.
    #[must_use]
    pub fn debuggee_pid(&self) -> Option<u32> {
        let pid = self.debuggee_pid.load(Ordering::SeqCst);
        if pid == 0 { None } else { Some(pid) }
    }

    /// Returns `true` if the adapter advertised `supportsTerminateRequest` in `initialize`.
    #[must_use]
    pub fn supports_terminate_request(&self) -> bool {
        self.supports_terminate_request
    }

    /// Returns `true` once the adapter has emitted an `exited` or `terminated` event.
    #[must_use]
    pub fn has_exited(&self) -> bool {
        self.event_hub.has_exited()
    }

    /// Sends DAP `terminate` using a short bounded timeout so graceful stop cannot hang.
    pub fn terminate(&mut self) -> Result<(), DapError> {
        let timeout = self.options.request_timeout.min(DISCONNECT_TIMEOUT);
        self.send_request_with_timeout("terminate", None, timeout)?;
        Ok(())
    }

    /// Waits until an `exited` or `terminated` event is observed or `timeout` elapses.
    pub fn wait_for_exit(&mut self, timeout: Duration) -> Result<(), DapError> {
        self.event_hub.wait_for_exit(timeout)
    }

    /// Disconnects from the debug adapter using a short bounded timeout so teardown cannot hang.
    pub fn disconnect(&mut self, terminate_debuggee: bool) -> Result<(), DapError> {
        let args = json!({ "terminateDebuggee": terminate_debuggee });
        let timeout = self.options.request_timeout.min(DISCONNECT_TIMEOUT);
        self.send_request_with_timeout("disconnect", Some(args), timeout)?;
        Ok(())
    }

    /// Force-kills and reaps the spawned adapter subprocess if it is still running.
    pub fn force_kill_adapter(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        // Best-effort termination and reaping of a spawned adapter process.
        if let Ok(None) = child.try_wait() {
            let _ = child.kill(); // Ignore error if process exited between try_wait and kill.
        }
        let _ = child.wait(); // Best-effort reap to avoid leaving a zombie process.
    }

    /// Waits for the first event named `name`, keeping unrelated events buffered.
    pub fn wait_for_event(&mut self, name: &str, timeout: Duration) -> Result<DapEvent, DapError> {
        self.event_hub.wait_for_event(name, timeout)
    }

    /// Waits for the adapter's `initialized` event.
    ///
    /// Safe to call either before or after `launch` (for example, `gdb -i dap` emits
    /// `initialized` immediately after `initialize`).
    pub fn wait_for_initialized(&mut self, timeout: Duration) -> Result<(), DapError> {
        self.event_hub.wait_for_event(EVENT_INITIALIZED, timeout)?;
        Ok(())
    }

    /// Waits for a `stopped` event while preserving unrelated events such as `output`.
    ///
    /// Returns [`DapError::UnexpectedExit`] if `exited` or `terminated` arrives first.
    pub fn wait_for_stopped(&mut self, timeout: Duration) -> Result<StoppedEvent, DapError> {
        self.event_hub.wait_for_stopped(timeout)
    }

    /// Drains all currently buffered events in FIFO order.
    #[must_use]
    pub fn drain_events(&mut self) -> Vec<DapEvent> {
        self.event_hub.drain_events()
    }

    /// Extracts all buffered `output` events, leaving non-output events buffered.
    #[must_use]
    pub fn drain_outputs(&mut self) -> Vec<OutputEvent> {
        self.event_hub.drain_outputs()
    }

    fn send_request(
        &mut self,
        command: &str,
        arguments: Option<Value>,
    ) -> Result<DapResponse, DapError> {
        self.send_request_with_timeout(command, arguments, self.options.request_timeout)
    }

    fn send_request_with_timeout(
        &mut self,
        command: &str,
        arguments: Option<Value>,
        timeout: Duration,
    ) -> Result<DapResponse, DapError> {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let mut payload = Map::new();
        payload.insert("seq".to_string(), json!(seq));
        payload.insert("type".to_string(), json!("request"));
        payload.insert("command".to_string(), json!(command));
        if let Some(args) = arguments {
            payload.insert("arguments".to_string(), args);
        }
        let serialized = serde_json::to_string(&Value::Object(payload))?;

        let (tx, rx) = mpsc::channel();
        {
            let mut pending = self.pending.lock().map_err(|_| DapError::ChannelClosed)?;
            pending.insert(seq, tx);
        }

        if let Err(err) = write_outbound(
            &self.writer,
            &self.redactor,
            self.options.verbose,
            self.options.traffic_sink.as_ref(),
            &serialized,
        ) {
            remove_pending(&self.pending, seq);
            return Err(err);
        }

        let response = match rx.recv_timeout(timeout) {
            Ok(result) => result?,
            Err(RecvTimeoutError::Timeout) => {
                remove_pending(&self.pending, seq);
                return Err(DapError::Timeout {
                    what: format!("response to '{command}'"),
                    duration: timeout,
                });
            }
            Err(RecvTimeoutError::Disconnected) => return Err(DapError::ChannelClosed),
        };

        if !response.success {
            let message = response
                .message
                .unwrap_or_else(|| "adapter returned success=false".to_string());
            return Err(DapError::AdapterError {
                command: response.command,
                message,
            });
        }

        Ok(response)
    }
}

impl Drop for DapClient {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };

        // Best-effort cleanup of a spawned adapter process; ignore errors because Drop cannot propagate them.
        if let Ok(None) = child.try_wait() {
            let _ = child.kill(); // Best-effort termination of lingering adapter process.
        }
        let _ = child.wait(); // Best-effort reap to avoid leaving a zombie process.
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_reader_loop<R: Read + Send + 'static>(
    reader: R,
    writer: SharedWriter,
    next_seq: Arc<AtomicI64>,
    pending: PendingMap,
    event_hub: Arc<EventHub>,
    debuggee_pid: Arc<AtomicU32>,
    redactor: RedactorFn,
    verbose: bool,
    traffic_sink: Option<TrafficSinkFn>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buf_reader = BufReader::new(reader);
        let close_reason = run_reader_loop(
            &mut buf_reader,
            &writer,
            &next_seq,
            &pending,
            &event_hub,
            &debuggee_pid,
            &redactor,
            verbose,
            traffic_sink.as_ref(),
        );
        fail_all_pending(&pending, &close_reason);
        event_hub.close(close_reason);
    })
}

#[allow(clippy::too_many_arguments)]
fn run_reader_loop<R: BufRead>(
    reader: &mut R,
    writer: &SharedWriter,
    next_seq: &AtomicI64,
    pending: &PendingMap,
    event_hub: &EventHub,
    debuggee_pid: &AtomicU32,
    redactor: &RedactorFn,
    verbose: bool,
    traffic_sink: Option<&TrafficSinkFn>,
) -> StreamCloseReason {
    loop {
        let raw_json = match transport::read_message(reader) {
            Ok(Some(json)) => json,
            Ok(None) => return StreamCloseReason::Disconnected,
            Err(err) => return close_reason_from_error(err),
        };

        DapOptions::log_traffic(
            redactor,
            verbose,
            traffic_sink,
            TrafficDirection::Recv,
            &raw_json,
        );

        let message: DapMessage = match serde_json::from_str(&raw_json) {
            Ok(msg) => msg,
            Err(err) => {
                let message = format!("failed to parse DAP message: {err}");
                tracing::warn!(target: "dap", %message, "terminating DAP reader loop");
                return StreamCloseReason::Framing(message);
            }
        };

        match message {
            DapMessage::Response(response) => deliver_response(pending, response),
            DapMessage::Event(event) => {
                if event.event == EVENT_PROCESS {
                    record_process_pid(&event, debuggee_pid);
                }
                event_hub.push(event);
            }
            DapMessage::Request(rev_req) => {
                reply_unsupported_reverse_request(
                    writer,
                    next_seq,
                    redactor,
                    verbose,
                    traffic_sink,
                    rev_req,
                );
            }
        }
    }
}

fn record_process_pid(event: &DapEvent, debuggee_pid: &AtomicU32) {
    let Some(body) = event.body.clone() else {
        return;
    };
    match serde_json::from_value::<ProcessEvent>(body) {
        Ok(process) => {
            if let Some(pid) = process.system_process_id
                && pid > 0
            {
                debuggee_pid.store(pid, Ordering::SeqCst);
            }
        }
        Err(err) => {
            tracing::debug!(target: "dap", %err, "failed to parse process event body");
        }
    }
}

fn deliver_response(pending: &PendingMap, response: DapResponse) {
    let waiter = {
        let Ok(mut map) = pending.lock() else {
            return;
        };
        map.remove(&response.request_seq)
    };

    if let Some(sender) = waiter {
        // Ignore send failure: the caller may have timed out and dropped the receiver.
        let _ = sender.send(Ok(response));
    } else {
        tracing::debug!(
            target: "dap",
            request_seq = response.request_seq,
            command = %response.command,
            "ignoring response for unknown or timed-out request"
        );
    }
}

fn reply_unsupported_reverse_request(
    writer: &SharedWriter,
    next_seq: &AtomicI64,
    redactor: &RedactorFn,
    verbose: bool,
    traffic_sink: Option<&TrafficSinkFn>,
    rev_req: DapReverseRequest,
) {
    tracing::debug!(
        target: "dap",
        seq = rev_req.seq,
        command = %rev_req.command,
        "declining unsupported reverse request"
    );

    let seq = next_seq.fetch_add(1, Ordering::Relaxed);
    let reply = json!({
        "seq": seq,
        "type": "response",
        "request_seq": rev_req.seq,
        "success": false,
        "command": rev_req.command,
        "message": "reverse request not supported by dbac",
    });

    if let Ok(serialized) = serde_json::to_string(&reply)
        && let Err(err) = write_outbound(writer, redactor, verbose, traffic_sink, &serialized)
    {
        tracing::warn!(target: "dap", %err, "failed to send reverse-request rejection");
    }
}

fn write_outbound(
    writer: &SharedWriter,
    redactor: &RedactorFn,
    verbose: bool,
    traffic_sink: Option<&TrafficSinkFn>,
    json: &str,
) -> Result<(), DapError> {
    DapOptions::log_traffic(
        redactor,
        verbose,
        traffic_sink,
        TrafficDirection::Send,
        json,
    );
    let mut guard = writer.lock().map_err(|_| DapError::ChannelClosed)?;
    transport::write_message(&mut *guard, json)
}

fn spawn_stderr_drain<R: Read + Send + 'static>(stderr: R, redactor: RedactorFn) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let masked = redactor(line.trim_end_matches(['\r', '\n']));
                    tracing::debug!(target: "dap.stderr", line = %masked, "adapter stderr");
                }
                Err(err) => {
                    tracing::debug!(target: "dap.stderr", %err, "stopped draining adapter stderr");
                    break;
                }
            }
        }
    })
}

fn fail_all_pending(pending: &PendingMap, reason: &StreamCloseReason) {
    let waiters: Vec<Sender<Result<DapResponse, DapError>>> = {
        let Ok(mut map) = pending.lock() else {
            return;
        };
        map.drain().map(|(_, sender)| sender).collect()
    };

    for sender in waiters {
        // Ignore send failure: caller may already have timed out or exited.
        let _ = sender.send(Err(reason.to_dap_error()));
    }
}

fn remove_pending(pending: &PendingMap, seq: i64) {
    if let Ok(mut map) = pending.lock() {
        map.remove(&seq);
    }
}

fn close_reason_from_error(err: DapError) -> StreamCloseReason {
    match err {
        DapError::Disconnected => StreamCloseReason::Disconnected,
        DapError::Framing(message) => StreamCloseReason::Framing(message),
        DapError::Io(io_err) => StreamCloseReason::Io(io_err.to_string()),
        other => StreamCloseReason::Framing(other.to_string()),
    }
}

fn parse_body_array<T: DeserializeOwned>(
    response: DapResponse,
    field: &str,
) -> Result<Vec<T>, DapError> {
    let Some(Value::Object(mut map)) = response.body else {
        return Ok(Vec::new());
    };
    let Some(items) = map.remove(field) else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_value(items)?)
}
