//! Debugger backend definitions and per-adapter launch configuration.

mod backend_adapter;
mod breakpoints;
mod error;
mod factory;
mod gdb_adapter;
mod lldb_adapter;
mod resolved_target;
pub mod rustc_info;
pub(crate) mod variable_format;

#[cfg(test)]
mod gdb_adapter_test;
#[cfg(test)]
mod lldb_adapter_test;
#[cfg(test)]
mod rustc_info_test;

pub use backend_adapter::BackendAdapter;
pub use error::BackendError;
pub use factory::adapter_for;
pub use gdb_adapter::GdbAdapter;
pub use lldb_adapter::LldbAdapter;
pub use lldb_adapter::parse_thread_info_return_value;
pub use resolved_target::ResolvedTarget;
