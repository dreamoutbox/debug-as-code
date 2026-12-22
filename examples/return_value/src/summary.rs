/// Result struct returned from `build_summary` for return-value inspection.
#[derive(Debug, Clone)]
pub struct Summary {
    pub label: String,
    pub total: i32,
}

impl Summary {
    /// Creates a new `Summary` with the given label and total.
    pub fn new(label: String, total: i32) -> Self {
        Self { label, total }
    }
}
