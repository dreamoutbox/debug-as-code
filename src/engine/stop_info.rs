/// Location and DAP frame identifiers for a stopped debuggee thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopInfo {
    pub file: String,
    pub line: u32,
    pub function: String,
    pub frame_id: i64,
    pub thread_id: i64,
}
