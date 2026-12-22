use std::cell::Cell;
use std::cell::RefCell;

use starlark::any::ProvidesStaticType;

use crate::script::BackendKind;
use crate::script::RecordedAction;

/// Mutable host state attached to `Evaluator::extra` during stub script evaluation.
#[derive(Debug, Default, ProvidesStaticType)]
pub(crate) struct ScriptHost {
    actions: RefCell<Vec<RecordedAction>>,
    next_request_id: Cell<usize>,
    backend_override: Option<BackendKind>,
}

impl ScriptHost {
    /// Creates a new stub host with an optional CLI backend override.
    pub(crate) fn new(backend_override: Option<BackendKind>) -> Self {
        Self {
            actions: RefCell::new(Vec::new()),
            next_request_id: Cell::new(0),
            backend_override,
        }
    }

    /// Returns the CLI backend override, if specified.
    pub(crate) fn backend_override(&self) -> Option<BackendKind> {
        self.backend_override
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
