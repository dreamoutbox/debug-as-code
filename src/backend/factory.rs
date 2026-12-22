use crate::backend::BackendAdapter;
use crate::backend::BackendError;
use crate::backend::GdbAdapter;
use crate::backend::LldbAdapter;
use crate::script::BackendKind;

/// Constructs the [`BackendAdapter`] implementation for the requested debugger backend.
pub fn adapter_for(kind: BackendKind) -> Result<Box<dyn BackendAdapter>, BackendError> {
    match kind {
        BackendKind::Lldb => Ok(Box::new(LldbAdapter::new())),
        BackendKind::Gdb => Ok(Box::new(GdbAdapter::new())),
    }
}
