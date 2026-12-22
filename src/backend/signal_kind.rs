//! Unix signal variants sent to debuggee processes without `unsafe` FFI.

/// Process signal sent via the system `kill` utility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignalKind {
    Terminate,
    Kill,
}

impl SignalKind {
    /// Returns the flag passed to the system `kill` executable for this signal.
    pub(crate) fn kill_flag(self) -> &'static str {
        match self {
            Self::Terminate => "-TERM",
            Self::Kill => "-KILL",
        }
    }
}
