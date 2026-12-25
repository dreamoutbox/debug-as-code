use std::cell::Cell;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use starlark::any::ProvidesStaticType;

use crate::engine::DebugSession;
use crate::engine::EngineError;
use crate::script::BackendKind;
use crate::script::HostMode;
use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::shell::ShellError;
use crate::vars::VarStore;

/// Mutable host state attached to `Evaluator::extra` during script evaluation.
#[derive(Debug, Default, ProvidesStaticType)]
pub(crate) struct ScriptHost {
    actions: RefCell<Vec<RecordedAction>>,
    next_request_id: Cell<usize>,
    backend_override: Option<BackendKind>,
    vars: VarStore,
    mode: HostMode,
    session: Option<RefCell<DebugSession>>,
    saw_infra_error: Cell<bool>,
}

impl ScriptHost {
    /// Creates a new host with the given backend override, variable store, and mode.
    pub(crate) fn new(
        backend_override: Option<BackendKind>,
        vars: VarStore,
        mode: HostMode,
    ) -> Self {
        Self {
            actions: RefCell::new(Vec::new()),
            next_request_id: Cell::new(0),
            backend_override,
            vars,
            mode,
            session: None,
            saw_infra_error: Cell::new(false),
        }
    }

    /// Creates a live host wired to a [`DebugSession`].
    pub(crate) fn with_session(
        backend_override: Option<BackendKind>,
        vars: VarStore,
        session: DebugSession,
    ) -> Self {
        Self {
            actions: RefCell::new(Vec::new()),
            next_request_id: Cell::new(0),
            backend_override,
            vars,
            mode: HostMode::Live,
            session: Some(RefCell::new(session)),
            saw_infra_error: Cell::new(false),
        }
    }

    /// Returns the CLI backend override, if specified.
    pub(crate) fn backend_override(&self) -> Option<BackendKind> {
        self.backend_override
    }

    /// Returns the environment variable store and shared redactor.
    pub(crate) fn vars(&self) -> &VarStore {
        &self.vars
    }

    /// Returns the active evaluation mode (`Check` or `Live`).
    pub(crate) fn mode(&self) -> HostMode {
        self.mode
    }

    /// Appends a planned action to the recorded list.
    pub(crate) fn record(&self, action: RecordedAction) {
        self.actions.borrow_mut().push(action);
    }

    /// Runs `operation` against the live [`DebugSession`] if one is attached.
    ///
    /// Returns `Ok(None)` in check mode or live evaluations without a debugger session.
    pub(crate) fn with_live_session<T>(
        &self,
        operation: impl FnOnce(&mut DebugSession) -> Result<T, EngineError>,
    ) -> Result<Option<T>, ScriptError> {
        if self.mode != HostMode::Live {
            return Ok(None);
        }
        let Some(cell) = self.session.as_ref() else {
            return Ok(None);
        };
        let mut session = cell.borrow_mut();
        if session.is_interrupted() {
            session.shutdown();
            self.saw_infra_error.set(true);
            return Err(ScriptError::Evaluation(
                EngineError::Interrupted.to_string(),
            ));
        }
        operation(&mut session).map(Some).map_err(|err| {
            if is_infra_error(&err) {
                self.saw_infra_error.set(true);
            }
            ScriptError::Evaluation(err.to_string())
        })
    }

    /// Returns the shared cancellation flag from the attached session, if any.
    pub(crate) fn interrupted_flag(&self) -> Option<Arc<AtomicBool>> {
        self.session
            .as_ref()
            .map(|cell| cell.borrow().interrupted_flag())
    }

    /// Marks that a live execution failure originated from debugger/HTTP infrastructure.
    pub(crate) fn mark_infra_error(&self) {
        self.saw_infra_error.set(true);
    }

    /// Returns true if a live session failure came from debugger/infra rather than script usage.
    pub(crate) fn saw_infra_error(&self) -> bool {
        self.saw_infra_error.get()
    }

    /// Forwards an already-redacted `print()` line to the live session reporter, if attached.
    pub(crate) fn emit_print(&self, masked_text: &str) {
        if let Some(cell) = self.session.as_ref() {
            cell.borrow_mut().print(masked_text);
        }
    }

    /// Allocates a monotonically increasing identifier for stub curl requests.
    pub(crate) fn allocate_request_id(&self) -> usize {
        let id = self.next_request_id.get();
        self.next_request_id.set(id + 1);
        id
    }

    /// Consumes the host, cleanly shuts down any attached session, and returns recorded actions.
    pub(crate) fn finish(self) -> Vec<RecordedAction> {
        if let Some(cell) = self.session {
            cell.into_inner().shutdown();
        }
        self.actions.into_inner()
    }

    /// Consumes the host on failure, dumping diagnostics if stopped, then shutting down cleanly.
    pub(crate) fn fail_and_finish(self) {
        if let Some(cell) = self.session {
            let mut session = cell.into_inner();
            session.dump_diagnostics();
            session.shutdown();
        }
    }
}

fn is_infra_error(err: &EngineError) -> bool {
    match err {
        EngineError::Shell(shell_err) => !matches!(shell_err, ShellError::NonZeroExit { .. }),
        EngineError::Backend(_)
        | EngineError::Dap(_)
        | EngineError::Http(_)
        | EngineError::Io(_)
        | EngineError::NoActiveThread
        | EngineError::NoStackFrame { .. }
        | EngineError::BreakpointTimeout { .. }
        | EngineError::Interrupted => true,
        _ => false,
    }
}
