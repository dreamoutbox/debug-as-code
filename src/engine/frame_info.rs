/// Indexed stack frame descriptor returned by stack inspection and selection APIs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameInfo {
    pub index: usize,
    pub frame_id: i64,
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub function: String,
}
