use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde_json::Value;

use crate::backend::BackendError;
use crate::backend::ResolvedTarget;
use crate::backend::StopOutcome;
use crate::dap::DapClient;
use crate::dap::Variable;
use crate::script::BackendKind;
use crate::script::BreakLocation;

/// Backend-specific configuration and DAP lifecycle hooks for a debugger adapter.
pub trait BackendAdapter {
    /// Returns the backend kind implemented by this adapter.
    fn kind(&self) -> BackendKind;

    /// Returns the executable name used to spawn the DAP adapter.
    fn command(&self) -> String;

    /// Returns CLI arguments passed to the DAP adapter executable.
    fn args(&self) -> Vec<String>;

    /// Returns extra environment variables passed to the DAP adapter process.
    fn adapter_env(&self) -> Vec<(String, String)>;

    /// Builds the adapter-specific DAP `launch` arguments JSON payload.
    fn launch_args(&self, spec: &ResolvedTarget) -> Value;

    /// Runs the adapter's initialize, launch, breakpoint registration, and configuration sequence.
    fn startup(
        &self,
        client: &mut DapClient,
        spec: &ResolvedTarget,
        breakpoints: &[BreakLocation],
        timeout: Duration,
    ) -> Result<(), BackendError>;

    /// Returns scope names that hold local variables and arguments for this adapter.
    fn local_scope_names(&self) -> &'static [&'static str];

    /// Extracts function arguments for `frame_id` as `(name, formatted_value)` pairs.
    fn extract_frame_args(
        &self,
        client: &mut DapClient,
        frame_id: i64,
    ) -> Result<Vec<(String, String)>, BackendError>;

    /// Extracts the return value immediately after a `stepOut` stop, if available.
    fn extract_return_value(
        &self,
        client: &mut DapClient,
        frame_id: i64,
        locals: &[Variable],
    ) -> Result<Option<String>, BackendError>;

    /// Stops the live debugged target, either gracefully (with timeout escalation) or by force-kill.
    fn stop_target(
        &self,
        client: &mut DapClient,
        stopped_thread_id: Option<i64>,
        kill: bool,
        grace_timeout: Duration,
        interrupted: &AtomicBool,
    ) -> Result<StopOutcome, BackendError>;
}
