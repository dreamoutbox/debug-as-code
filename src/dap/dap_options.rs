//! Configuration options for a [`DapClient`](crate::dap::DapClient).

use crate::dap::RedactorFn;
use crate::dap::TrafficDirection;
use crate::dap::TrafficSinkFn;
use crate::dap::redactor;
use std::fmt;
use std::time::Duration;

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Options controlling timeouts, verbose traffic output, and secret redaction.
#[derive(Clone)]
pub struct DapOptions {
    pub request_timeout: Duration,
    pub verbose: bool,
    pub redactor: Option<RedactorFn>,
    pub traffic_sink: Option<TrafficSinkFn>,
}

impl Default for DapOptions {
    fn default() -> Self {
        Self {
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            verbose: false,
            redactor: None,
            traffic_sink: None,
        }
    }
}

impl fmt::Debug for DapOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DapOptions")
            .field("request_timeout", &self.request_timeout)
            .field("verbose", &self.verbose)
            .field("has_redactor", &self.redactor.is_some())
            .field("has_traffic_sink", &self.traffic_sink.is_some())
            .finish()
    }
}

impl DapOptions {
    /// Returns the configured redactor or an identity fallback.
    pub(crate) fn resolved_redactor(&self) -> RedactorFn {
        // Cloning the Arc handle shares the callback without copying state.
        self.redactor
            .as_ref()
            .cloned()
            .unwrap_or_else(redactor::identity_redactor)
    }

    /// Logs a DAP frame after masking secrets via the configured redactor.
    pub(crate) fn log_traffic(
        redactor: &RedactorFn,
        verbose: bool,
        traffic_sink: Option<&TrafficSinkFn>,
        direction: TrafficDirection,
        raw_json: &str,
    ) {
        let masked = redactor(raw_json);
        tracing::debug!(target: "dap", %direction, body = %masked, "dap message");

        if !verbose {
            return;
        }

        let line = format!("{direction} {masked}");
        if let Some(sink) = traffic_sink {
            sink(&line);
        } else {
            tracing::info!(target: "dap", %direction, body = %masked, "dap traffic");
        }
    }
}
