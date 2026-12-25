use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::io;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use crate::backend::BackendAdapter;
use crate::backend::ResolvedTarget;
use crate::backend::StopOutcome;
use crate::backend::adapter_for;
use crate::backend::rustc_info;
use crate::backend::variable_format;
use crate::dap::DapClient;
use crate::dap::DapError;
use crate::dap::DapOptions;
use crate::dap::StackFrame;
use crate::dap::StoppedEvent;
use crate::dap::TrafficSinkFn;
use crate::dap::Variable;
use crate::engine::EngineError;
use crate::engine::FrameInfo;
use crate::engine::StopInfo;
use crate::http;
use crate::http::CurlHandle;
use crate::http::CurlRequest;
use crate::http::CurlResponse;
use crate::http::HttpError;
use crate::report::Reporter;
use crate::script::BackendKind;
use crate::script::BreakLocation;
use crate::script::StepKind;
use crate::script::TargetSpec;
use crate::shell;
use crate::shell::ShellError;
use crate::shell::ShellOptions;
use crate::shell::ShellResult;
use crate::vars::Redactor;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_STOP_TIMEOUT: Duration = Duration::from_secs(5);
const INTERRUPT_POLL_INTERVAL: Duration = Duration::from_millis(50);
const MAX_DIAGNOSTIC_FRAMES: u32 = 20;
const DEFAULT_STACK_LIMIT: u32 = 20;

/// Coordinates a live debugger session, DAP client, backend adapter, and reporter.
pub struct DebugSession {
    script_dir: PathBuf,
    backend_override: Option<BackendKind>,
    target: Option<TargetSpec>,
    timeout: Duration,
    breakpoints: Vec<BreakLocation>,
    client: Option<DapClient>,
    adapter: Option<Box<dyn BackendAdapter>>,
    current_stop: Option<StopInfo>,
    selected_frame: Option<FrameInfo>,
    last_return: Option<String>,
    curl_handles: Vec<CurlHandle>,
    interrupted: Arc<AtomicBool>,
    redactor: Redactor,
    reporter: Box<dyn Reporter>,
    verbose: bool,
}

impl fmt::Debug for DebugSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DebugSession")
            .field("script_dir", &self.script_dir)
            .field("backend_override", &self.backend_override)
            .field("has_target", &self.target.is_some())
            .field("timeout", &self.timeout)
            .field("breakpoint_count", &self.breakpoints.len())
            .field("running", &self.client.is_some())
            .field("current_stop", &self.current_stop)
            .field("selected_frame", &self.selected_frame)
            .field("curl_handle_count", &self.curl_handles.len())
            .field("verbose", &self.verbose)
            .finish()
    }
}

impl DebugSession {
    /// Creates a new idle debug session whose relative paths resolve against `script_dir`.
    #[must_use]
    pub fn new(
        script_dir: PathBuf,
        backend_override: Option<BackendKind>,
        redactor: Redactor,
        reporter: Box<dyn Reporter>,
        verbose: bool,
    ) -> Self {
        let normalized_dir = if script_dir.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            script_dir
        };
        Self {
            script_dir: normalized_dir,
            backend_override,
            target: None,
            timeout: DEFAULT_TIMEOUT,
            breakpoints: Vec::new(),
            client: None,
            adapter: None,
            current_stop: None,
            selected_frame: None,
            last_return: None,
            curl_handles: Vec::new(),
            interrupted: Arc::new(AtomicBool::new(false)),
            redactor,
            reporter,
            verbose,
        }
    }

    /// Attaches a shared cancellation flag (for example set by a Ctrl-C handler).
    #[must_use]
    pub fn with_interrupted_flag(mut self, flag: Arc<AtomicBool>) -> Self {
        self.interrupted = flag;
        self
    }

    /// Returns a cloned handle to the shared cancellation flag.
    #[must_use]
    pub fn interrupted_flag(&self) -> Arc<AtomicBool> {
        // Cloning the Arc shares the underlying AtomicBool across waits and signal handlers.
        Arc::clone(&self.interrupted)
    }

    /// Returns `true` if cancellation has been requested.
    #[must_use]
    pub fn is_interrupted(&self) -> bool {
        self.interrupted.load(Ordering::SeqCst)
    }

    /// Registers the target executable and launch options.
    pub fn set_target(&mut self, spec: TargetSpec) -> Result<(), EngineError> {
        if self.client.is_some() {
            return Err(EngineError::SessionAlreadyRunning);
        }
        self.timeout = spec.timeout;
        self.target = Some(spec);
        Ok(())
    }

    /// Records a breakpoint to be installed when `start()` launches the adapter.
    pub fn add_breakpoint(&mut self, location: BreakLocation) -> Result<(), EngineError> {
        if self.client.is_some() {
            return Err(EngineError::SessionAlreadyRunning);
        }
        self.breakpoints.push(location);
        Ok(())
    }

    /// Spawns the configured backend adapter and starts the target debuggee.
    pub fn start(&mut self) -> Result<(), EngineError> {
        if self.client.is_some() {
            return Err(EngineError::SessionAlreadyRunning);
        }
        let spec = self.target.as_ref().ok_or(EngineError::TargetNotSet)?;
        let backend_kind = self.backend_override.unwrap_or(spec.backend);
        let adapter = adapter_for(backend_kind)?;

        let program = rustc_info::resolve_path(&self.script_dir, &spec.program);
        let cwd = match spec.cwd.as_deref() {
            Some(raw_cwd) => rustc_info::resolve_path(&self.script_dir, raw_cwd),
            None => self
                .script_dir
                .canonicalize()
                .or_else(|_| env::current_dir())
                .unwrap_or_else(|_| self.script_dir.clone()),
        };

        let resolved = ResolvedTarget {
            program,
            args: spec.args.clone(),
            env: spec.env.clone(),
            cwd,
        };

        let resolved_breakpoints: Vec<BreakLocation> = self
            .breakpoints
            .iter()
            .map(|bp| match bp {
                BreakLocation::FileLine { file, line } => {
                    let abs = rustc_info::resolve_path(&self.script_dir, file);
                    BreakLocation::FileLine {
                        file: abs.to_string_lossy().into_owned(),
                        line: *line,
                    }
                }
                BreakLocation::Function(name) => BreakLocation::Function(name.clone()),
            })
            .collect();

        let traffic_sink: Option<TrafficSinkFn> = if self.verbose {
            Some(Arc::new(|line: &str| {
                // `DapOptions::log_traffic` has already redacted secrets before invoking the sink.
                let mut stderr = io::stderr().lock();
                if let Err(err) = writeln!(stderr, "[dap] {line}") {
                    tracing::debug!(target: "engine", %err, "failed to write verbose DAP line");
                }
            }))
        } else {
            None
        };

        let options = DapOptions {
            request_timeout: self.timeout,
            verbose: self.verbose,
            redactor: Some(self.redactor.as_dap_redactor()),
            traffic_sink,
        };

        let mut client = DapClient::spawn(
            &adapter.command(),
            &adapter.args(),
            &adapter.adapter_env(),
            options,
        )?;
        adapter.startup(&mut client, &resolved, &resolved_breakpoints, self.timeout)?;

        let program_label = spec.program.clone();
        self.client = Some(client);
        self.adapter = Some(adapter);
        self.current_stop = None;
        self.selected_frame = None;
        self.last_return = None;
        self.reporter.on_target_start(&program_label);
        Ok(())
    }

    /// Stops the live debuggee session (gracefully or via force-kill) while preserving
    /// `target` and `breakpoints` so `start()` can be called again.
    pub fn stop(
        &mut self,
        kill: bool,
        timeout_override: Option<Duration>,
    ) -> Result<StopOutcome, EngineError> {
        if self.client.is_none() || self.adapter.is_none() {
            return Err(EngineError::SessionNotRunning);
        }
        let Some(mut client) = self.client.take() else {
            return Err(EngineError::SessionNotRunning);
        };
        let Some(adapter) = self.adapter.take() else {
            return Err(EngineError::SessionNotRunning);
        };

        let stopped_thread_id = self.current_stop.take().map(|stop| stop.thread_id);
        self.selected_frame = None;
        self.last_return = None;
        for handle in self.curl_handles.drain(..) {
            handle.kill();
        }

        let grace_timeout = timeout_override.unwrap_or(DEFAULT_STOP_TIMEOUT);
        let outcome = adapter.stop_target(
            &mut client,
            stopped_thread_id,
            kill,
            grace_timeout,
            &self.interrupted,
        )?;
        drop(client);
        drop(adapter);

        self.reporter.on_target_stop(outcome);
        Ok(outcome)
    }

    /// Waits until the debuggee hits a breakpoint (optionally matching `location`).
    ///
    /// If a different breakpoint is hit first, execution automatically continues until
    /// `location` matches or the timeout expires.
    pub fn wait_break(
        &mut self,
        location: Option<&BreakLocation>,
        timeout_override: Option<Duration>,
    ) -> Result<StopInfo, EngineError> {
        // If a previous step or wait left the debuggee stopped, continue so we wait for the next hit.
        if let Some(current) = self.current_stop.take() {
            self.selected_frame = None;
            self.client_mut()?.continue_exec(current.thread_id)?;
        }
        self.selected_frame = None;

        let total_timeout = timeout_override.unwrap_or(self.timeout);
        let deadline = Instant::now() + total_timeout;

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let loc_label = location
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "<any>".to_owned());
                return Err(EngineError::BreakpointTimeout {
                    location: loc_label,
                    timeout: total_timeout,
                });
            }

            let stopped = match self.wait_for_stopped_interruptible(remaining) {
                Ok(event) => event,
                Err(EngineError::Dap(DapError::Timeout { .. })) => {
                    let loc_label = location
                        .map(ToString::to_string)
                        .unwrap_or_else(|| "<any>".to_owned());
                    return Err(EngineError::BreakpointTimeout {
                        location: loc_label,
                        timeout: total_timeout,
                    });
                }
                Err(err) => return Err(err),
            };
            let stop = self.fetch_stop_info(stopped.thread_id)?;

            if matches_stop(&stop, location, &self.script_dir) {
                self.current_stop = Some(stop.clone());
                self.selected_frame = None;
                self.reporter.on_stop(&stop.file, stop.line, &stop.function);
                return Ok(stop);
            }

            tracing::debug!(
                target: "engine",
                file = %stop.file,
                line = stop.line,
                function = %stop.function,
                "continuing past non-matching stop"
            );
            self.client_mut()?.continue_exec(stop.thread_id)?;
        }
    }

    /// Evaluates `expr` in the current frame and reports it via the reporter.
    pub fn show(&mut self, expr: &str) -> Result<String, EngineError> {
        let value = self.evaluate_expr(expr)?;
        self.reporter.on_show(expr, &value);
        Ok(value)
    }

    /// Evaluates `expr` in the current frame and returns the formatted value.
    pub fn value(&mut self, expr: &str) -> Result<String, EngineError> {
        self.evaluate_expr(expr)
    }

    /// Returns up to `limit` stack frames (default 20) for the currently stopped thread.
    pub fn stack(&mut self, limit: Option<u32>) -> Result<Vec<FrameInfo>, EngineError> {
        let effective_limit = limit.unwrap_or(DEFAULT_STACK_LIMIT);
        self.fetch_frames(effective_limit)
    }

    /// Fetches stack frames, marks the active frame, and reports them via the reporter.
    pub fn show_stack(&mut self, limit: Option<u32>) -> Result<Vec<FrameInfo>, EngineError> {
        let frames = self.stack(limit)?;
        let active_index = self.active_frame_index();
        let formatted: Vec<String> = frames
            .iter()
            .map(|frame| format_indexed_stack_frame(frame, frame.index == active_index))
            .collect();
        self.reporter.on_stack_trace(&formatted);
        Ok(frames)
    }

    /// Selects stack frame `index` (0 = innermost) for subsequent inspection calls.
    pub fn select_frame(&mut self, index: usize) -> Result<FrameInfo, EngineError> {
        let requested = u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
        let fetch_limit = requested.max(DEFAULT_STACK_LIMIT);
        let frames = self.fetch_frames(fetch_limit)?;
        let total = frames.len();
        let Some(frame) = frames.into_iter().nth(index) else {
            return Err(EngineError::InvalidFrameIndex { index, total });
        };
        self.reporter
            .on_frame_select(frame.index, &frame.file, frame.line, &frame.function);
        // Retain the selected frame on the session while returning a copy to the caller.
        self.selected_frame = Some(frame.clone());
        Ok(frame)
    }

    /// Collects variables from the backend's local scopes for the active frame.
    pub fn locals(&mut self) -> Result<Vec<(String, String)>, EngineError> {
        let frame_id = self.active_frame_id()?;
        self.collect_locals(frame_id)
    }

    /// Collects and reports variables from the backend's local scopes for the active frame.
    pub fn show_locals(&mut self) -> Result<Vec<(String, String)>, EngineError> {
        let entries = self.locals()?;
        self.reporter.on_locals(&entries);
        Ok(entries)
    }

    /// Collects function arguments for the active frame via the backend adapter.
    pub fn args(&mut self) -> Result<Vec<(String, String)>, EngineError> {
        let frame_id = self.active_frame_id()?;
        let client = self.client.as_mut().ok_or(EngineError::SessionNotRunning)?;
        let adapter = self
            .adapter
            .as_ref()
            .ok_or(EngineError::SessionNotRunning)?;
        Ok(adapter.extract_frame_args(client, frame_id)?)
    }

    /// Collects and reports function arguments for the active frame.
    pub fn show_args(&mut self) -> Result<Vec<(String, String)>, EngineError> {
        let entries = self.args()?;
        self.reporter.on_args(&entries);
        Ok(entries)
    }

    /// Performs a `step_over` or `step_into` operation and updates the current stop.
    pub fn step(&mut self, kind: StepKind) -> Result<StopInfo, EngineError> {
        let thread_id = self.require_stop()?.thread_id;
        let timeout = self.timeout;
        {
            let client = self.client_mut()?;
            match kind {
                StepKind::Over => client.next(thread_id)?,
                StepKind::Into => client.step_in(thread_id)?,
                StepKind::Out => client.step_out(thread_id)?,
            }
        }
        self.current_stop = None;
        self.selected_frame = None;

        let stopped = self.wait_for_stopped_interruptible(timeout)?;
        let stop = self.fetch_stop_info(stopped.thread_id)?;
        self.current_stop = Some(stop.clone());
        self.selected_frame = None;
        self.reporter
            .on_step(kind, &stop.file, stop.line, &stop.function);
        Ok(stop)
    }

    /// Steps out of the current frame, captures the return value if available, and reports it.
    pub fn step_out(&mut self) -> Result<Option<String>, EngineError> {
        let stop = self.step(StepKind::Out)?;
        let locals = self.fetch_local_variables(stop.frame_id)?;

        let client = self.client.as_mut().ok_or(EngineError::SessionNotRunning)?;
        let adapter = self
            .adapter
            .as_ref()
            .ok_or(EngineError::SessionNotRunning)?;
        let return_value = adapter.extract_return_value(client, stop.frame_id, &locals)?;

        if let Some(ref_value) = return_value.as_ref() {
            self.last_return = Some(ref_value.clone());
            self.reporter.on_return_value(ref_value);
        } else {
            self.last_return = None;
        }
        Ok(return_value)
    }

    /// Returns the return value captured by the most recent `step_out()`.
    #[must_use]
    pub fn last_return(&self) -> Option<&str> {
        self.last_return.as_deref()
    }

    /// Resumes execution of the stopped debuggee thread.
    pub fn resume(&mut self) -> Result<(), EngineError> {
        let thread_id = self.require_stop()?.thread_id;
        self.client_mut()?.continue_exec(thread_id)?;
        self.current_stop = None;
        self.selected_frame = None;
        self.reporter.on_resume();
        Ok(())
    }

    /// Spawns a background `curl` request, tracks it for shutdown cleanup, and logs a redacted summary.
    pub fn spawn_curl(
        &mut self,
        request: &CurlRequest,
    ) -> Result<(CurlHandle, Duration), EngineError> {
        let args = request.to_curl_args(&self.script_dir);
        let masked_args = self.redactor.redact(&args.join(" "));
        self.reporter.on_info(&format!("CURL {masked_args}"));
        let handle = CurlHandle::spawn(&args)
            .map_err(|err| EngineError::Http(redact_http_error(&self.redactor, err)))?;
        // Cloning the handle shares the underlying Arc so shutdown can kill pending requests.
        self.curl_handles.push(handle.clone());
        Ok((handle, self.timeout))
    }

    /// Reports completion metadata for a finished `curl` request.
    pub fn report_curl_response(&mut self, response: &CurlResponse) {
        self.reporter.on_info(&format!(
            "CURL status={} duration_ms={}",
            response.status, response.duration_ms
        ));
    }

    /// Polls `url` until an HTTP response is received or the timeout expires.
    pub fn wait_http(
        &mut self,
        url: &str,
        timeout_override: Option<Duration>,
    ) -> Result<(), EngineError> {
        let timeout = timeout_override.unwrap_or(self.timeout);
        let masked_url = self.redactor.redact(url);
        self.reporter.on_info(&format!("WAIT_HTTP {masked_url}"));
        let flag = Arc::clone(&self.interrupted);
        http::wait_http_interruptible(url, timeout, Some(&flag)).map_err(|err| match err {
            HttpError::Interrupted => EngineError::Interrupted,
            other => EngineError::Http(redact_http_error(&self.redactor, other)),
        })
    }

    /// Pauses script execution for `duration`, waking promptly if interrupted.
    pub fn sleep(&mut self, duration: Duration) -> Result<(), EngineError> {
        let deadline = Instant::now() + duration;
        loop {
            if self.is_interrupted() {
                return Err(EngineError::Interrupted);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(());
            }
            thread::sleep(remaining.min(INTERRUPT_POLL_INTERVAL));
        }
    }

    /// Runs a shell command synchronously, resolving relative `cwd` against `script_dir`.
    ///
    /// Returns [`ShellError::NonZeroExit`] when `check` is `true` and the command exits non-zero.
    pub fn run_shell(
        &mut self,
        cmd: &str,
        cwd: Option<&str>,
        env: &BTreeMap<String, String>,
        timeout_override: Option<Duration>,
        check: bool,
    ) -> Result<ShellResult, EngineError> {
        let resolved_cwd = match cwd {
            Some(raw) => rustc_info::resolve_path(&self.script_dir, raw),
            None => self
                .script_dir
                .canonicalize()
                .unwrap_or_else(|_| self.script_dir.clone()),
        };
        let options = ShellOptions {
            cwd: resolved_cwd,
            env: env.clone(),
            timeout: timeout_override.unwrap_or(self.timeout),
        };

        self.reporter.on_shell_start(cmd);
        let result =
            shell::run_shell_command(cmd, &options, Some(&self.interrupted)).map_err(|err| {
                match err {
                    ShellError::Interrupted => EngineError::Interrupted,
                    other => EngineError::Shell(redact_shell_error(&self.redactor, other)),
                }
            })?;
        self.reporter
            .on_shell_result(cmd, result.exit_code, result.duration_ms);

        if check && result.exit_code != 0 {
            return Err(EngineError::Shell(ShellError::NonZeroExit {
                exit_code: result.exit_code,
                stderr: self.redactor.redact(result.stderr.trim()),
            }));
        }
        Ok(result)
    }

    /// Emits a script `print()` line through the session reporter.
    pub fn print(&mut self, text: &str) {
        self.reporter.on_print(text);
    }

    /// Emits stack trace and locals through the reporter if stopped and not interrupted.
    ///
    /// Best-effort: adapter query errors are logged and suppressed so the original failure
    /// error is preserved.
    pub fn dump_diagnostics(&mut self) {
        if self.is_interrupted() {
            return;
        }
        let Some(stop) = self.current_stop.clone() else {
            return;
        };

        let frames = self.fetch_diagnostic_frames(stop.thread_id);
        if !frames.is_empty() {
            self.reporter.on_stack_trace(&frames);
        }

        match self.collect_locals(stop.frame_id) {
            Ok(entries) => {
                self.reporter.on_locals(&entries);
            }
            Err(err) => {
                tracing::debug!(target: "engine", %err, "failed to collect locals for diagnostics");
            }
        }
    }

    /// Kills any pending background `curl` processes, disconnects from the adapter, and clears live state.
    pub fn shutdown(&mut self) {
        for handle in self.curl_handles.drain(..) {
            handle.kill();
        }
        if let Some(mut client) = self.client.take()
            && let Err(err) = client.disconnect(true)
        {
            tracing::debug!(target: "engine", %err, "disconnect during shutdown returned error");
        }
        self.adapter = None;
        self.current_stop = None;
        self.selected_frame = None;
    }

    fn client_mut(&mut self) -> Result<&mut DapClient, EngineError> {
        self.client.as_mut().ok_or(EngineError::SessionNotRunning)
    }

    fn require_stop(&self) -> Result<&StopInfo, EngineError> {
        self.current_stop.as_ref().ok_or(EngineError::NotStopped)
    }

    pub(crate) fn active_frame_id(&self) -> Result<i64, EngineError> {
        if let Some(frame) = self.selected_frame.as_ref() {
            return Ok(frame.frame_id);
        }
        if let Some(stop) = self.current_stop.as_ref() {
            return Ok(stop.frame_id);
        }
        Err(EngineError::NotStopped)
    }

    fn active_frame_index(&self) -> usize {
        self.selected_frame.as_ref().map_or(0, |frame| frame.index)
    }

    fn fetch_frames(&mut self, limit: u32) -> Result<Vec<FrameInfo>, EngineError> {
        let thread_id = self.require_stop()?.thread_id;
        let frames = self
            .client_mut()?
            .stack_trace(thread_id, Some(0), Some(limit))?;
        Ok(frames
            .into_iter()
            .enumerate()
            .map(|(index, frame)| stack_frame_to_info(index, frame))
            .collect())
    }

    fn fetch_stop_info(&mut self, stopped_thread_id: Option<i64>) -> Result<StopInfo, EngineError> {
        let client = self.client_mut()?;
        let thread_id = match stopped_thread_id {
            Some(id) => id,
            None => client
                .threads()?
                .first()
                .map(|thread| thread.id)
                .ok_or(EngineError::NoActiveThread)?,
        };

        let frames = client.stack_trace(thread_id, Some(0), Some(1))?;
        let top = frames
            .into_iter()
            .next()
            .ok_or(EngineError::NoStackFrame { thread_id })?;

        let file = top
            .source
            .and_then(|source| source.path.or(source.name))
            .unwrap_or_default();

        Ok(StopInfo {
            file,
            line: top.line,
            function: top.name,
            frame_id: top.id,
            thread_id,
        })
    }

    fn evaluate_expr(&mut self, expr: &str) -> Result<String, EngineError> {
        let frame_id = self.active_frame_id()?;
        let client = self.client_mut()?;
        let result = client.evaluate(expr, Some(frame_id), "watch")?;

        if !result.result.is_empty() {
            return Ok(result.result);
        }
        if result.variables_reference > 0 {
            let children = client.variables(result.variables_reference)?;
            return Ok(variable_format::format_children(client, &children, 0)?);
        }
        Ok(String::new())
    }

    fn wait_for_stopped_interruptible(
        &mut self,
        timeout: Duration,
    ) -> Result<StoppedEvent, EngineError> {
        let deadline = Instant::now() + timeout;
        loop {
            if self.is_interrupted() {
                return Err(EngineError::Interrupted);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(EngineError::Dap(DapError::Timeout {
                    what: "event 'stopped'".to_owned(),
                    duration: timeout,
                }));
            }
            let slice = remaining.min(INTERRUPT_POLL_INTERVAL);
            match self.client_mut()?.wait_for_stopped(slice) {
                Ok(stopped) => return Ok(stopped),
                Err(DapError::Timeout { .. }) => continue,
                Err(err) => return Err(EngineError::Dap(err)),
            }
        }
    }

    fn fetch_diagnostic_frames(&mut self, thread_id: i64) -> Vec<String> {
        let client = match self.client_mut() {
            Ok(client) => client,
            Err(_) => return Vec::new(),
        };
        match client.stack_trace(thread_id, Some(0), Some(MAX_DIAGNOSTIC_FRAMES)) {
            Ok(frames) => frames.iter().map(format_stack_frame).collect(),
            Err(err) => {
                tracing::debug!(target: "engine", %err, "failed to fetch stack trace for diagnostics");
                Vec::new()
            }
        }
    }

    fn collect_locals(&mut self, frame_id: i64) -> Result<Vec<(String, String)>, EngineError> {
        let locals = self.fetch_local_variables(frame_id)?;
        let client = self.client.as_mut().ok_or(EngineError::SessionNotRunning)?;
        Ok(variable_format::format_variable_pairs(client, &locals)?)
    }

    fn fetch_local_variables(&mut self, frame_id: i64) -> Result<Vec<Variable>, EngineError> {
        let client = self.client.as_mut().ok_or(EngineError::SessionNotRunning)?;
        let adapter = self
            .adapter
            .as_ref()
            .ok_or(EngineError::SessionNotRunning)?;
        let allowed_scopes = adapter.local_scope_names();

        let scopes = client.scopes(frame_id)?;
        let mut variables = Vec::new();
        for scope in scopes {
            if !allowed_scopes.contains(&scope.name.as_str()) {
                continue;
            }
            let scope_vars = client.variables(scope.variables_reference)?;
            variables.extend(scope_vars);
        }
        Ok(variables)
    }
}

impl Drop for DebugSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) fn paths_match(stop_file: &str, requested_file: &str, script_dir: &Path) -> bool {
    let stop_path = Path::new(stop_file);
    let resolved_req = rustc_info::resolve_path(script_dir, requested_file);

    if let (Ok(canon_stop), Ok(canon_req)) = (stop_path.canonicalize(), resolved_req.canonicalize())
        && canon_stop == canon_req
    {
        return true;
    }

    let norm_stop = stop_file.replace('\\', "/");
    let norm_req = requested_file.replace('\\', "/");
    let trimmed_req = norm_req.trim_start_matches("./");
    norm_stop == norm_req
        || norm_stop == trimmed_req
        || norm_stop.ends_with(&format!("/{trimmed_req}"))
}

fn matches_stop(stop: &StopInfo, location: Option<&BreakLocation>, script_dir: &Path) -> bool {
    let Some(target) = location else {
        return true;
    };
    match target {
        BreakLocation::FileLine { file, line } => {
            stop.line == *line && paths_match(&stop.file, file, script_dir)
        }
        BreakLocation::Function(name) => {
            stop.function == *name || stop.function.ends_with(&format!("::{name}"))
        }
    }
}

fn stack_frame_to_info(index: usize, frame: StackFrame) -> FrameInfo {
    let file = frame
        .source
        .and_then(|source| source.path.or(source.name))
        .unwrap_or_default();
    FrameInfo {
        index,
        frame_id: frame.id,
        file,
        line: frame.line,
        column: frame.column,
        function: frame.name,
    }
}

pub(crate) fn format_indexed_stack_frame(frame: &FrameInfo, is_active: bool) -> String {
    let marker = if is_active { "*" } else { " " };
    let location = if frame.file.is_empty() {
        String::new()
    } else if frame.line > 0 {
        format!(" ({}:{})", frame.file, frame.line)
    } else {
        format!(" ({})", frame.file)
    };
    format!("{marker} #{} {}{location}", frame.index, frame.function)
}

fn format_stack_frame(frame: &StackFrame) -> String {
    let source_path = frame
        .source
        .as_ref()
        .and_then(|source| source.path.as_deref().or(source.name.as_deref()));
    match source_path {
        Some(path) if frame.line > 0 => format!("{} ({path}:{})", frame.name, frame.line),
        Some(path) => format!("{} ({path})", frame.name),
        None => frame.name.clone(),
    }
}

fn redact_http_error(redactor: &Redactor, err: HttpError) -> HttpError {
    match err {
        HttpError::CurlFailed { status, stderr } => HttpError::CurlFailed {
            status,
            stderr: redactor.redact(&stderr),
        },
        HttpError::InvalidStatus { raw } => HttpError::InvalidStatus {
            raw: redactor.redact(&raw),
        },
        HttpError::ChildError(message) => HttpError::ChildError(redactor.redact(&message)),
        other => other,
    }
}

fn redact_shell_error(redactor: &Redactor, err: ShellError) -> ShellError {
    match err {
        ShellError::NonZeroExit { exit_code, stderr } => ShellError::NonZeroExit {
            exit_code,
            stderr: redactor.redact(&stderr),
        },
        ShellError::ChildError(message) => ShellError::ChildError(redactor.redact(&message)),
        other => other,
    }
}
