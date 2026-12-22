//! Redaction and traffic-observer callback aliases for decoupling from `vars`.

use std::sync::Arc;

/// Callback that masks sensitive values inside a text string.
pub type RedactorFn = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// Callback that receives redacted DAP traffic lines when verbose logging is enabled.
pub type TrafficSinkFn = Arc<dyn Fn(&str) + Send + Sync>;

/// Returns a redactor callback that leaves input text unchanged.
#[must_use]
pub fn identity_redactor() -> RedactorFn {
    Arc::new(|text: &str| text.to_string())
}
