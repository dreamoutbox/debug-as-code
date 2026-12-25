use std::fmt;

use allocative::Allocative;
use starlark::any::ProvidesStaticType;
use starlark::starlark_simple_value;
use starlark::values::Heap;
use starlark::values::NoSerialize;
use starlark::values::StarlarkValue;
use starlark::values::Value;
use starlark::values::starlark_value;

/// Starlark value returned by `shell(...)` representing a completed command invocation.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, Allocative)]
pub struct ShellResultValue {
    exit_code: i32,
    stdout: String,
    stderr: String,
    duration_ms: i64,
}

impl ShellResultValue {
    /// Creates a new `ShellResultValue`.
    #[must_use]
    pub fn new(exit_code: i32, stdout: String, stderr: String, duration_ms: i64) -> Self {
        Self {
            exit_code,
            stdout,
            stderr,
            duration_ms,
        }
    }

    /// Creates a deterministic placeholder shell result for stub evaluation.
    #[must_use]
    pub fn stub() -> Self {
        Self::new(0, "<stub:stdout>".to_owned(), String::new(), 0)
    }
}

impl fmt::Display for ShellResultValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ShellResult(exit_code={}, duration_ms={})",
            self.exit_code, self.duration_ms
        )
    }
}

starlark_simple_value!(ShellResultValue);

#[starlark_value(type = "ShellResult")]
impl<'v> StarlarkValue<'v> for ShellResultValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        match attribute {
            "exit_code" => Some(heap.alloc(self.exit_code)),
            "stdout" => Some(heap.alloc_str(&self.stdout).to_value()),
            "stderr" => Some(heap.alloc_str(&self.stderr).to_value()),
            "duration_ms" => Some(heap.alloc(self.duration_ms)),
            _ => None,
        }
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        matches!(attribute, "exit_code" | "stdout" | "stderr" | "duration_ms")
    }

    fn dir_attr(&self) -> Vec<String> {
        vec![
            "exit_code".to_owned(),
            "stdout".to_owned(),
            "stderr".to_owned(),
            "duration_ms".to_owned(),
        ]
    }
}
