//! Debugger backend definitions and per-adapter launch configuration.

mod backend_adapter;
mod error;
mod factory;
mod lldb_adapter;
mod resolved_target;
pub mod rustc_info;

#[cfg(test)]
mod lldb_adapter_test;

pub use backend_adapter::BackendAdapter;
pub use error::BackendError;
pub use factory::adapter_for;
pub use lldb_adapter::LldbAdapter;
pub use lldb_adapter::parse_thread_info_return_value;
pub use resolved_target::ResolvedTarget;
