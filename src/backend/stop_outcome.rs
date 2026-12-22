//! Outcome reported when stopping a debugged target.

/// Describes how a live debugged target terminated during `stop(...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopOutcome {
    /// Target exited cleanly after a graceful stop signal or DAP `terminate`.
    Graceful,
    /// Target was immediately force-killed because `kill = True` was requested.
    ForceKilled,
    /// Target did not exit within the grace timeout (or was interrupted) and was force-killed.
    ForceKilledAfterTimeout,
}

impl StopOutcome {
    /// Returns `true` if the target required force-killing.
    #[must_use]
    pub fn killed(self) -> bool {
        !matches!(self, Self::Graceful)
    }

    /// Returns `true` if a graceful stop timed out or was interrupted and escalated to kill.
    #[must_use]
    pub fn escalated(self) -> bool {
        matches!(self, Self::ForceKilledAfterTimeout)
    }
}
