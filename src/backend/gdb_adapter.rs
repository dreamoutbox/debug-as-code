use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::backend::BackendAdapter;
use crate::backend::BackendError;
use crate::backend::ResolvedTarget;
use crate::backend::StopOutcome;
use crate::backend::breakpoints;
use crate::backend::rustc_info;
use crate::backend::termination;
use crate::backend::variable_format;
use crate::dap::DapClient;
use crate::dap::Variable;
use crate::script::BackendKind;
use crate::script::BreakLocation;

const GDB_ADAPTER_COMMAND: &str = "gdb";
const GDB_ADAPTER_ID: &str = "gdb";
const GDB_ARGS_SCOPE: &str = "Arguments";
const GDB_LOCAL_SCOPES: &[&str] = &[GDB_ARGS_SCOPE, "Locals"];
const GDB_RETURN_LOCAL_NAME: &str = "(return)";

/// DAP adapter implementation for GNU GDB (`gdb -i dap`).
#[derive(Clone, Debug)]
pub struct GdbAdapter {
    etc_dir: Option<PathBuf>,
    commit_hash: Option<String>,
    rust_src_dir: Option<PathBuf>,
}

impl GdbAdapter {
    /// Creates a `GdbAdapter`, discovering `rustc`'s pretty-printer and source paths dynamically.
    #[must_use]
    pub fn new() -> Self {
        Self {
            etc_dir: rustc_info::rust_etc_dir(),
            commit_hash: rustc_info::rustc_commit_hash(),
            rust_src_dir: rustc_info::rust_src_dir(),
        }
    }

    /// Creates a `GdbAdapter` with explicit Rust pretty-printer and source mapping paths.
    #[must_use]
    pub fn with_rust_paths(
        etc_dir: Option<PathBuf>,
        commit_hash: Option<String>,
        rust_src_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            etc_dir,
            commit_hash,
            rust_src_dir,
        }
    }
}

impl Default for GdbAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl BackendAdapter for GdbAdapter {
    fn kind(&self) -> BackendKind {
        BackendKind::Gdb
    }

    fn command(&self) -> String {
        GDB_ADAPTER_COMMAND.to_owned()
    }

    fn args(&self) -> Vec<String> {
        let mut args = vec![
            "-i".to_owned(),
            "dap".to_owned(),
            "-iex".to_owned(),
            "handle SIGTERM nostop pass".to_owned(),
        ];

        if let Some(etc_dir) = self.etc_dir.as_ref() {
            let etc_str = etc_dir.to_string_lossy();
            args.push(format!("--directory={etc_str}"));
            args.push("-iex".to_owned());
            args.push(format!("add-auto-load-safe-path {etc_str}"));

            if let (Some(commit), Some(src_dir)) =
                (self.commit_hash.as_deref(), self.rust_src_dir.as_ref())
            {
                let src_str = src_dir.to_string_lossy();
                args.push("-iex".to_owned());
                args.push(format!("set substitute-path /rustc/{commit} {src_str}"));
            }
        }

        args
    }

    fn adapter_env(&self) -> Vec<(String, String)> {
        let Some(etc_dir) = self.etc_dir.as_ref() else {
            return Vec::new();
        };
        let existing = env::var("PYTHONPATH").ok();
        let value = build_pythonpath(existing.as_deref(), etc_dir);
        vec![("PYTHONPATH".to_owned(), value)]
    }

    fn launch_args(&self, spec: &ResolvedTarget) -> Value {
        let mut env_object = Map::new();
        for (key, val) in &spec.env {
            env_object.insert(key.clone(), Value::String(val.clone()));
        }

        let mut args = Map::new();
        args.insert("program".to_owned(), json!(spec.program.to_string_lossy()));
        args.insert("args".to_owned(), json!(spec.args));
        args.insert("cwd".to_owned(), json!(spec.cwd.to_string_lossy()));
        // gdb -i dap expects launch.env as a JSON object rather than an array of KEY=VALUE strings.
        args.insert("env".to_owned(), Value::Object(env_object));
        // Stop at main entry so breakpoints and configurationDone do not race with a running inferior.
        args.insert("stopAtBeginningOfMainSubprogram".to_owned(), json!(true));

        Value::Object(args)
    }

    fn startup(
        &self,
        client: &mut DapClient,
        spec: &ResolvedTarget,
        breakpoints: &[BreakLocation],
        timeout: Duration,
    ) -> Result<(), BackendError> {
        client.initialize(GDB_ADAPTER_ID)?;
        // gdb -i dap emits `initialized` right after `initialize`, before `launch` is sent.
        client.wait_for_initialized(timeout)?;
        client.launch(self.launch_args(spec))?;

        let initial_stop = client.wait_for_stopped(timeout)?;
        breakpoints::register_breakpoints(client, spec, breakpoints, "backend.gdb")?;
        client.configuration_done()?;

        let thread_id = match initial_stop.thread_id {
            Some(id) => id,
            None => client
                .threads()?
                .first()
                .map(|thread| thread.id)
                .ok_or(BackendError::NoActiveThread)?,
        };
        client.continue_exec(thread_id)?;
        Ok(())
    }

    fn local_scope_names(&self) -> &'static [&'static str] {
        GDB_LOCAL_SCOPES
    }

    fn extract_frame_args(
        &self,
        client: &mut DapClient,
        frame_id: i64,
    ) -> Result<Vec<(String, String)>, BackendError> {
        let scopes = client.scopes(frame_id)?;
        let Some(args_scope) = scopes.iter().find(|scope| scope.name == GDB_ARGS_SCOPE) else {
            return Ok(Vec::new());
        };
        let vars = client.variables(args_scope.variables_reference)?;
        Ok(variable_format::format_variable_pairs(client, &vars)?)
    }

    fn extract_return_value(
        &self,
        client: &mut DapClient,
        _frame_id: i64,
        locals: &[Variable],
    ) -> Result<Option<String>, BackendError> {
        let Some(var) = locals.iter().find(|var| var.name == GDB_RETURN_LOCAL_NAME) else {
            return Ok(None);
        };
        let formatted = variable_format::format_variable_value(client, var, 0)?;
        if formatted.is_empty() {
            Ok(None)
        } else {
            Ok(Some(formatted))
        }
    }

    fn stop_target(
        &self,
        client: &mut DapClient,
        stopped_thread_id: Option<i64>,
        kill: bool,
        grace_timeout: Duration,
        interrupted: &AtomicBool,
    ) -> Result<StopOutcome, BackendError> {
        if kill {
            return Ok(termination::force_kill_session(client));
        }
        if client.has_exited() {
            return Ok(termination::disconnect_already_exited(client));
        }
        if client.supports_terminate_request() {
            if let Err(err) = client.terminate() {
                tracing::debug!(
                    target: "backend.gdb",
                    %err,
                    "DAP terminate returned error; waiting/escalating"
                );
            }
            return termination::finish_graceful_or_escalate(client, grace_timeout, interrupted);
        }
        if client.debuggee_pid().is_some() {
            return termination::sigterm_and_wait(
                client,
                stopped_thread_id,
                grace_timeout,
                interrupted,
            );
        }
        Ok(termination::disconnect_already_exited(client))
    }
}

pub(crate) fn build_pythonpath(existing: Option<&str>, etc_dir: &Path) -> String {
    let etc_str = etc_dir.to_string_lossy();
    match existing {
        Some(current) if !current.is_empty() => format!("{current}:{etc_str}"),
        _ => etc_str.into_owned(),
    }
}
