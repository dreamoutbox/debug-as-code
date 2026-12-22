use std::fmt;

/// Debugger stepping operations exposed to scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepKind {
    /// Execute to the next line in the current frame (`step_over`).
    Over,
    /// Step into a call on the current line (`step_into`).
    Into,
    /// Step out of the current function (`step_out`).
    Out,
}

impl StepKind {
    /// Returns the corresponding script builtin name.
    #[must_use]
    pub const fn builtin_name(self) -> &'static str {
        match self {
            Self::Over => "step_over",
            Self::Into => "step_into",
            Self::Out => "step_out",
        }
    }

    /// Returns the short step direction label (`"over"`, `"into"`, or `"out"`).
    #[must_use]
    pub const fn direction(self) -> &'static str {
        match self {
            Self::Over => "over",
            Self::Into => "into",
            Self::Out => "out",
        }
    }
}

impl fmt::Display for StepKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.builtin_name())
    }
}
