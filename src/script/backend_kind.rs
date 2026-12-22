use std::fmt;
use std::str::FromStr;

use crate::script::ScriptError;
use crate::script::parse_backend;

/// Supported debugger adapter backends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackendKind {
    /// LLVM's `lldb-dap` adapter.
    Lldb,
    /// GNU GDB in DAP mode (`gdb -i dap`).
    Gdb,
}

impl BackendKind {
    /// Returns the canonical lowercase backend identifier used in scripts and CLI flags.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lldb => "lldb",
            Self::Gdb => "gdb",
        }
    }
}

impl fmt::Display for BackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BackendKind {
    type Err = ScriptError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_backend(s)
    }
}
