//! Debug session engine coordinating debugger and HTTP execution.

mod debug_session;
mod error;
mod stop_info;

#[cfg(test)]
mod debug_session_test;

pub use debug_session::DebugSession;
pub use error::EngineError;
pub use stop_info::StopInfo;
