use starlark::PrintHandler;

/// Print handler used during `--check` stub evaluation to route `print()` to `tracing::debug!`.
pub(crate) struct StubPrintHandler;

impl PrintHandler for StubPrintHandler {
    fn println(&self, text: &str) -> starlark::Result<()> {
        tracing::debug!(target: "dbac::script::check", "{text}");
        Ok(())
    }
}
