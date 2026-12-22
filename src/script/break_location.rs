use std::fmt;

/// Resolved breakpoint target declared in a script.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BreakLocation {
    /// Source file path and 1-based line number.
    FileLine { file: String, line: u32 },
    /// Function symbol name.
    Function(String),
}

impl fmt::Display for BreakLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FileLine { file, line } => write!(f, "{file}:{line}"),
            Self::Function(name) => write!(f, "function={name}"),
        }
    }
}
