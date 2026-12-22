use std::collections::BTreeMap;
use std::path::PathBuf;

/// Target launch configuration with absolute paths resolved relative to the script directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTarget {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
}
