use std::fmt;

use allocative::Allocative;
use starlark::any::ProvidesStaticType;
use starlark::environment::Methods;
use starlark::environment::MethodsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::values::NoSerialize;
use starlark::values::StarlarkValue;
use starlark::values::starlark_value;

use crate::script::RecordedAction;
use crate::script::builtins::host_from_eval;
use crate::script::values::ResponseValue;

/// Starlark handle returned by `curl(...)` representing an in-flight HTTP request.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, Allocative)]
pub struct RequestValue {
    id: usize,
}

impl RequestValue {
    /// Creates a new `RequestValue` identified by `id`.
    #[must_use]
    pub fn new(id: usize) -> Self {
        Self { id }
    }
}

impl fmt::Display for RequestValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Request(id={})", self.id)
    }
}

starlark_simple_value!(RequestValue);

#[starlark_value(type = "Request")]
impl<'v> StarlarkValue<'v> for RequestValue {
    fn get_methods() -> Option<&'static Methods> {
        starlark::methods_static!(RES = request_methods);
        Some(RES.methods())
    }
}

#[starlark_module]
fn request_methods(builder: &mut MethodsBuilder) {
    fn wait(
        this: &RequestValue,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<ResponseValue> {
        let host = host_from_eval(eval)?;
        host.record(RecordedAction::WaitRequest { id: this.id });
        Ok(ResponseValue::stub())
    }
}
