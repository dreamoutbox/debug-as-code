use std::cell::RefCell;

use starlark::PrintHandler;

use crate::script::ScriptHost;
use crate::vars::Redactor;

/// Print handler that masks registered secrets before emitting or capturing `print()` output.
pub(crate) struct RedactingPrintHandler<'a> {
    redactor: Redactor,
    captured: Option<RefCell<Vec<String>>>,
    host: Option<&'a ScriptHost>,
}

impl RedactingPrintHandler<'static> {
    /// Creates a print handler that masks secrets and emits lines via `tracing::debug!`.
    pub(crate) fn for_tracing(redactor: Redactor) -> Self {
        Self {
            redactor,
            captured: None,
            host: None,
        }
    }

    /// Creates a print handler that masks secrets, emits lines via `tracing::debug!`,
    /// and retains each masked line for callers.
    pub(crate) fn capturing(redactor: Redactor) -> Self {
        Self {
            redactor,
            captured: Some(RefCell::new(Vec::new())),
            host: None,
        }
    }
}

impl<'a> RedactingPrintHandler<'a> {
    /// Creates a print handler that masks secrets, forwards lines to the session reporter
    /// in real time, and retains each masked line for callers.
    pub(crate) fn for_session(redactor: Redactor, host: &'a ScriptHost) -> Self {
        Self {
            redactor,
            captured: Some(RefCell::new(Vec::new())),
            host: Some(host),
        }
    }

    /// Consumes the handler and returns any captured masked lines.
    pub(crate) fn into_captured(self) -> Vec<String> {
        self.captured.map(RefCell::into_inner).unwrap_or_default()
    }
}

impl PrintHandler for RedactingPrintHandler<'_> {
    fn println(&self, text: &str) -> starlark::Result<()> {
        let masked = self.redactor.redact(text);
        tracing::debug!(target: "dbac::script::print", "{masked}");
        if let Some(host) = self.host {
            host.emit_print(&masked);
        }
        if let Some(captured) = self.captured.as_ref() {
            captured.borrow_mut().push(masked);
        }
        Ok(())
    }
}
