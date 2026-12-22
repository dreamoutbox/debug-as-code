//! Direction label for logged DAP traffic frames.

use std::fmt;

/// Indicates whether a DAP message was sent to or received from the adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrafficDirection {
    Send,
    Recv,
}

impl TrafficDirection {
    /// Returns the short directional marker used in verbose traffic logs.
    #[must_use]
    pub fn as_arrow(self) -> &'static str {
        match self {
            Self::Send => "->",
            Self::Recv => "<-",
        }
    }
}

impl fmt::Display for TrafficDirection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_arrow())
    }
}
