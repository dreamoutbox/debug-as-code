use std::fmt;

use allocative::Allocative;
use starlark::any::ProvidesStaticType;
use starlark::starlark_simple_value;
use starlark::values::Heap;
use starlark::values::NoSerialize;
use starlark::values::StarlarkValue;
use starlark::values::Value;
use starlark::values::starlark_value;

use crate::engine::FrameInfo;

/// Starlark value representing a single stack frame returned by `stack()` or `select_frame()`.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, Allocative)]
pub struct FrameValue {
    index: usize,
    function: String,
    file: String,
    line: u32,
    column: u32,
}

impl FrameValue {
    /// Creates a new `FrameValue`.
    #[must_use]
    pub fn new(index: usize, function: String, file: String, line: u32, column: u32) -> Self {
        Self {
            index,
            function,
            file,
            line,
            column,
        }
    }

    /// Creates a `FrameValue` from an engine [`FrameInfo`].
    #[must_use]
    pub fn from_frame_info(info: FrameInfo) -> Self {
        Self::new(info.index, info.function, info.file, info.line, info.column)
    }

    /// Creates a deterministic placeholder frame for check-mode evaluation.
    #[must_use]
    pub fn stub(index: usize) -> Self {
        Self::new(index, "<stub>".to_owned(), "<stub>".to_owned(), 0, 0)
    }

    /// Returns the zero-based frame index.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }
}

impl fmt::Display for FrameValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Frame(#{} {}:{} {})",
            self.index, self.file, self.line, self.function
        )
    }
}

starlark_simple_value!(FrameValue);

#[starlark_value(type = "Frame")]
impl<'v> StarlarkValue<'v> for FrameValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        match attribute {
            "index" => Some(heap.alloc(i32::try_from(self.index).unwrap_or(i32::MAX))),
            "function" => Some(heap.alloc_str(&self.function).to_value()),
            "file" => Some(heap.alloc_str(&self.file).to_value()),
            "line" => Some(heap.alloc(self.line)),
            "column" => Some(heap.alloc(self.column)),
            _ => None,
        }
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        matches!(attribute, "index" | "function" | "file" | "line" | "column")
    }

    fn dir_attr(&self) -> Vec<String> {
        vec![
            "index".to_owned(),
            "function".to_owned(),
            "file".to_owned(),
            "line".to_owned(),
            "column".to_owned(),
        ]
    }
}
