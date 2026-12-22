use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::script::BackendKind;
use crate::script::format_duration;

/// Debuggee launch configuration declared by `target(...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: Option<String>,
    pub backend: BackendKind,
    pub timeout: Duration,
}

impl fmt::Display for TargetSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "target({}, args={:?}, backend={}, timeout={}",
            self.program,
            self.args,
            self.backend,
            format_duration(self.timeout),
        )?;
        if !self.env.is_empty() {
            write!(f, ", env={:?}", self.env)?;
        }
        if let Some(cwd) = self.cwd.as_deref() {
            write!(f, ", cwd={cwd}")?;
        }
        f.write_str(")")
    }
}
