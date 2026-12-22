use std::fmt;

use allocative::Allocative;
use starlark::any::ProvidesStaticType;
use starlark::starlark_simple_value;
use starlark::values::Heap;
use starlark::values::NoSerialize;
use starlark::values::StarlarkValue;
use starlark::values::Value;
use starlark::values::starlark_value;

/// Starlark value returned by `Request.wait()` representing an HTTP response.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, Allocative)]
pub struct ResponseValue {
    status: i32,
    body: String,
    duration_ms: i64,
}

impl ResponseValue {
    /// Creates a new `ResponseValue`.
    #[must_use]
    pub fn new(status: i32, body: String, duration_ms: i64) -> Self {
        Self {
            status,
            body,
            duration_ms,
        }
    }

    /// Creates a deterministic placeholder response for stub evaluation.
    #[must_use]
    pub fn stub() -> Self {
        Self::new(200, "<stub:body>".to_owned(), 0)
    }
}

impl fmt::Display for ResponseValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Response(status={}, duration_ms={})",
            self.status, self.duration_ms
        )
    }
}

starlark_simple_value!(ResponseValue);

#[starlark_value(type = "Response")]
impl<'v> StarlarkValue<'v> for ResponseValue {
    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        match attribute {
            "status" => Some(heap.alloc(self.status)),
            "body" => Some(heap.alloc_str(&self.body).to_value()),
            "duration_ms" => Some(heap.alloc(self.duration_ms)),
            _ => None,
        }
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        matches!(attribute, "status" | "body" | "duration_ms")
    }

    fn dir_attr(&self) -> Vec<String> {
        vec![
            "status".to_owned(),
            "body".to_owned(),
            "duration_ms".to_owned(),
        ]
    }
}
