use std::fmt;

use allocative::Allocative;
use starlark::any::ProvidesStaticType;
use starlark::starlark_simple_value;
use starlark::values::Heap;
use starlark::values::NoSerialize;
use starlark::values::StarlarkValue;
use starlark::values::Value;
use starlark::values::starlark_value;

/// Starlark value returned by `wait_break(...)` exposing stop location metadata.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, Allocative)]
pub struct StopValue {
    file: String,
    line: u32,
    function: String,
}

impl StopValue {
    /// Creates a new `StopValue` with the given source location and function name.
    #[must_use]
    pub fn new(file: String, line: u32, function: String) -> Self {
        Self {
            file,
            line,
            function,
        }
    }
}

impl fmt::Display for StopValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Stop({}:{} {})", self.file, self.line, self.function)
    }
}

starlark_simple_value!(StopValue);

#[starlark_value(type = "Stop")]
impl<'v> StarlarkValue<'v> for StopValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        match attribute {
            "file" => Some(heap.alloc_str(&self.file).to_value()),
            "line" => Some(heap.alloc(self.line)),
            "function" => Some(heap.alloc_str(&self.function).to_value()),
            _ => None,
        }
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        matches!(attribute, "file" | "line" | "function")
    }

    fn dir_attr(&self) -> Vec<String> {
        vec!["file".to_owned(), "line".to_owned(), "function".to_owned()]
    }
}
