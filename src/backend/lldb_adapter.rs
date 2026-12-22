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

const LLDB_ADAPTER_COMMAND: &str = "lldb-dap";
const LLDB_ADAPTER_ID: &str = "lldb";
const LLDB_LOCAL_SCOPES: &[&str] = &["Locals"];
const RETURN_VALUE_PREFIX: &str = "Return value:";
const RETURN_LOCAL_NAMES: &[&str] = &["(return)", "(Return Value)"];

/// DAP adapter implementation for LLVM's `lldb-dap`.
#[derive(Clone, Debug)]
pub struct LldbAdapter {
    lookup_script: Option<PathBuf>,
}

impl LldbAdapter {
    /// Creates an `LldbAdapter`, discovering `rustc`'s `lldb_lookup.py` script dynamically.
    #[must_use]
    pub fn new() -> Self {
        Self {
            lookup_script: rustc_info::lldb_lookup_script(),
        }
    }

    /// Creates an `LldbAdapter` with an explicit Rust pretty-printer script path.
    #[must_use]
    pub fn with_lookup_script(lookup_script: Option<PathBuf>) -> Self {
        Self { lookup_script }
    }
}

impl Default for LldbAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl BackendAdapter for LldbAdapter {
    fn kind(&self) -> BackendKind {
        BackendKind::Lldb
    }

    fn command(&self) -> String {
        LLDB_ADAPTER_COMMAND.to_owned()
    }

    fn args(&self) -> Vec<String> {
        Vec::new()
    }

    fn adapter_env(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn launch_args(&self, spec: &ResolvedTarget) -> Value {
        let env_entries: Vec<String> = spec
            .env
            .iter()
            .map(|(key, val)| format!("{key}={val}"))
            .collect();

        let mut args = Map::new();
        args.insert("program".to_owned(), json!(spec.program.to_string_lossy()));
        args.insert("args".to_owned(), json!(spec.args));
        args.insert("cwd".to_owned(), json!(spec.cwd.to_string_lossy()));
        args.insert("env".to_owned(), json!(env_entries));
        args.insert("stopOnEntry".to_owned(), json!(false));
        // Allow external SIGTERM to pass straight to the debuggee instead of pausing LLDB.
        args.insert(
            "postRunCommands".to_owned(),
            json!(["process handle SIGTERM -p true -s false"]),
        );

        if let Some(script) = self.lookup_script.as_ref() {
            let escaped = script.to_string_lossy().replace('"', "\\\"");
            let command = format!("command script import \"{escaped}\"");
            args.insert("initCommands".to_owned(), json!([command]));
        }

        Value::Object(args)
    }

    fn startup(
        &self,
        client: &mut DapClient,
        spec: &ResolvedTarget,
        breakpoints: &[BreakLocation],
        timeout: Duration,
    ) -> Result<(), BackendError> {
        client.initialize(LLDB_ADAPTER_ID)?;
        client.launch(self.launch_args(spec))?;
        client.wait_for_initialized(timeout)?;
        breakpoints::register_breakpoints(client, spec, breakpoints, "backend.lldb")?;
        client.configuration_done()?;
        Ok(())
    }

    fn local_scope_names(&self) -> &'static [&'static str] {
        LLDB_LOCAL_SCOPES
    }

    fn extract_return_value(
        &self,
        client: &mut DapClient,
        frame_id: i64,
        locals: &[Variable],
    ) -> Result<Option<String>, BackendError> {
        if let Some(var) = locals
            .iter()
            .find(|var| RETURN_LOCAL_NAMES.contains(&var.name.as_str()))
        {
            let formatted = variable_format::format_variable_value(client, var, 0)?;
            if !formatted.is_empty() {
                return Ok(Some(formatted));
            }
        }

        let eval = client.evaluate("thread info", Some(frame_id), "repl")?;
        let parsed = parse_thread_info_return_value(&eval.result);
        if parsed.is_none() {
            tracing::debug!(
                target: "backend.lldb",
                raw = %eval.result,
                "thread info did not contain a Return value line"
            );
        }
        Ok(parsed)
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
        termination::sigterm_and_wait(client, stopped_thread_id, grace_timeout, interrupted)
    }
}

/// Parses the `Return value:` line from `lldb-dap`'s `evaluate("thread info", context: "repl")`.
///
/// Extracts the formatted value after ` = ` when present (so `(int) $0 = 35` becomes `"35"`
/// and structs preserve all pretty-printed fields), falling back to the remainder after
/// `Return value:`.
///
/// ```
/// use dbac::backend::parse_thread_info_return_value;
///
/// let output = "thread #1: tid = 1, stop reason = step out\nReturn value: (int) $0 = 35\n";
/// assert_eq!(parse_thread_info_return_value(output), Some("35".to_owned()));
/// ```
#[must_use]
pub fn parse_thread_info_return_value(output: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix(RETURN_VALUE_PREFIX) else {
            continue;
        };
        let rest = rest.trim();
        if rest.is_empty() {
            return None;
        }
        if let Some((_, value_part)) = rest.split_once(" = ") {
            let value = value_part.trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
        return Some(rest.to_owned());
    }
    None
}
