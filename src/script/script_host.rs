use std::cell::Cell;
use std::cell::RefCell;

use starlark::any::ProvidesStaticType;

use crate::script::BackendKind;
use crate::script::HostMode;
use crate::script::RecordedAction;
use crate::vars::VarStore;

/// Mutable host state attached to `Evaluator::extra` during script evaluation.
#[derive(Debug, Default, ProvidesStaticType)]
pub(crate) struct ScriptHost {
    actions: RefCell<Vec<RecordedAction>>,
    next_request_id: Cell<usize>,
    backend_override: Option<BackendKind>,
    vars: VarStore,
    mode: HostMode,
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

    /// Allocates a monotonically increasing identifier for stub curl requests.
    pub(crate) fn allocate_request_id(&self) -> usize {
        let id = self.next_request_id.get();
        self.next_request_id.set(id + 1);
        id
    }

    /// Consumes the host and returns all recorded actions in evaluation order.
    pub(crate) fn into_actions(self) -> Vec<RecordedAction> {
        self.actions.into_inner()
    }
}
