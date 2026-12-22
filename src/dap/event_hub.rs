//! Thread-safe DAP event queue with timeout-based waiting.

use crate::dap::DapError;
use crate::dap::DapEvent;
use crate::dap::ExitedEvent;
use crate::dap::OutputEvent;
use crate::dap::StoppedEvent;
use crate::dap::event_state::EventState;
use crate::dap::event_state::StreamCloseReason;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Condvar;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

const EVENT_STOPPED: &str = "stopped";
const EVENT_EXITED: &str = "exited";
const EVENT_TERMINATED: &str = "terminated";
const EVENT_OUTPUT: &str = "output";

/// Coordinates incoming events between the reader thread and client callers.
#[derive(Debug, Default)]
pub(crate) struct EventHub {
    state: Mutex<EventState>,
    condvar: Condvar,
}

impl EventHub {
    /// Creates an empty event hub.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Appends a received event and notifies waiting callers.
    pub(crate) fn push(&self, event: DapEvent) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if matches!(event.event.as_str(), EVENT_EXITED | EVENT_TERMINATED) {
            state.exited = true;
        }
        state.events.push_back(event);
        self.condvar.notify_all();
    }

    /// Returns `true` once an `exited` or `terminated` event has been received.
    pub(crate) fn has_exited(&self) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        state.exited
    }

    /// Waits until an `exited` or `terminated` event has been received.
    ///
    /// Returns `Ok(())` immediately if an exit event was already observed.
    pub(crate) fn wait_for_exit(&self, timeout: Duration) -> Result<(), DapError> {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().map_err(|_| DapError::ChannelClosed)?;

        loop {
            if state.exited {
                return Ok(());
            }

            if let Some(err) = state.closed_error() {
                return Err(err);
            }

            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return Err(DapError::Timeout {
                    what: "event 'exited' or 'terminated'".to_string(),
                    duration: timeout,
                });
            };
            if remaining.is_zero() {
                return Err(DapError::Timeout {
                    what: "event 'exited' or 'terminated'".to_string(),
                    duration: timeout,
                });
            }

            let (next_state, _) = self
                .condvar
                .wait_timeout(state, remaining)
                .map_err(|_| DapError::ChannelClosed)?;
            state = next_state;
        }
    }

    /// Marks the event stream as closed and wakes all waiting callers.
    pub(crate) fn close(&self, reason: StreamCloseReason) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.close_reason = Some(reason);
        self.condvar.notify_all();
    }

    /// Waits for the first buffered or incoming event with the given `name`.
    ///
    /// Non-matching events remain buffered in FIFO order.
    pub(crate) fn wait_for_event(
        &self,
        name: &str,
        timeout: Duration,
    ) -> Result<DapEvent, DapError> {
        let what = format!("event '{name}'");
        self.wait_matching(&what, timeout, |ev| ev.event == name)
    }

    /// Waits for a `stopped` event while preserving unrelated buffered events.
    ///
    /// Returns [`DapError::UnexpectedExit`] if `exited` or `terminated` arrives first.
    pub(crate) fn wait_for_stopped(&self, timeout: Duration) -> Result<StoppedEvent, DapError> {
        let event = self.wait_matching("event 'stopped'", timeout, |ev| {
            matches!(
                ev.event.as_str(),
                EVENT_STOPPED | EVENT_EXITED | EVENT_TERMINATED
            )
        })?;
        parse_stop_or_exit(event)
    }

    fn wait_matching<F>(
        &self,
        what: &str,
        timeout: Duration,
        predicate: F,
    ) -> Result<DapEvent, DapError>
    where
        F: Fn(&DapEvent) -> bool,
    {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().map_err(|_| DapError::ChannelClosed)?;

        loop {
            if let Some(index) = state.events.iter().position(&predicate)
                && let Some(event) = state.events.remove(index)
            {
                return Ok(event);
            }

            if let Some(err) = state.closed_error() {
                return Err(err);
            }

            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return Err(DapError::Timeout {
                    what: what.to_string(),
                    duration: timeout,
                });
            };
            if remaining.is_zero() {
                return Err(DapError::Timeout {
                    what: what.to_string(),
                    duration: timeout,
                });
            }

            let (next_state, _) = self
                .condvar
                .wait_timeout(state, remaining)
                .map_err(|_| DapError::ChannelClosed)?;
            state = next_state;
        }
    }

    /// Drains and returns all currently buffered events in FIFO order.
    pub(crate) fn drain_events(&self) -> Vec<DapEvent> {
        let Ok(mut state) = self.state.lock() else {
            return Vec::new();
        };
        state.events.drain(..).collect()
    }

    /// Extracts and parses all buffered `output` events, leaving other events intact.
    pub(crate) fn drain_outputs(&self) -> Vec<OutputEvent> {
        let Ok(mut state) = self.state.lock() else {
            return Vec::new();
        };

        let mut outputs = Vec::new();
        let mut remaining = VecDeque::with_capacity(state.events.len());
        for event in state.events.drain(..) {
            if event.event == EVENT_OUTPUT {
                let body = event.body.unwrap_or(Value::Null);
                match serde_json::from_value::<OutputEvent>(body) {
                    Ok(output) => outputs.push(output),
                    Err(err) => {
                        tracing::warn!(target: "dap", %err, "failed to parse output event body");
                    }
                }
            } else {
                remaining.push_back(event);
            }
        }
        state.events = remaining;
        outputs
    }
}

fn parse_stop_or_exit(event: DapEvent) -> Result<StoppedEvent, DapError> {
    match event.event.as_str() {
        EVENT_STOPPED => {
            let body = event.body.unwrap_or(Value::Null);
            Ok(serde_json::from_value(body)?)
        }
        EVENT_EXITED => {
            let reason = event
                .body
                .and_then(|body| serde_json::from_value::<ExitedEvent>(body).ok())
                .map(|exited| format!("debuggee exited with code {}", exited.exit_code))
                .unwrap_or_else(|| "debuggee exited before stopped event".to_string());
            Err(DapError::UnexpectedExit { reason })
        }
        EVENT_TERMINATED => Err(DapError::UnexpectedExit {
            reason: "adapter terminated before stopped event".to_string(),
        }),
        other => Err(DapError::Framing(format!(
            "unexpected event while waiting for stopped: {other}"
        ))),
    }
}
