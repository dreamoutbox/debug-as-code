use std::fmt;
use std::time::Duration;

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

use crate::http::CurlHandle;
use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::script::builtins::host_from_eval;
use crate::script::values::ResponseValue;

/// Starlark handle returned by `curl(...)` representing an in-flight HTTP request.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, Allocative)]
pub struct RequestValue {
    id: usize,
    #[allocative(skip)]
    handle: Option<CurlHandle>,
    #[allocative(skip)]
    timeout: Duration,
}

impl RequestValue {
    /// Creates a stub `RequestValue` identified by `id` (used in check mode).
    #[must_use]
    pub fn new(id: usize) -> Self {
        Self {
            id,
            handle: None,
            timeout: Duration::ZERO,
        }
    }

    /// Creates a live `RequestValue` backed by a spawned [`CurlHandle`].
    #[must_use]
    pub fn live(id: usize, handle: CurlHandle, timeout: Duration) -> Self {
        Self {
            id,
            handle: Some(handle),
            timeout,
        }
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
        let response = match this.handle.as_ref() {
            Some(handle) => {
                // Block outside any RefCell borrow of DebugSession.
                let interrupted = host.interrupted_flag();
                let curl_resp = handle
                    .wait_interruptible(this.timeout, interrupted.as_deref())
                    .map_err(|err| {
                        host.mark_infra_error();
                        let masked = host.vars().redactor().redact(&err.to_string());
                        ScriptError::Evaluation(masked)
                    })?;
                host.with_live_session(|session| {
                    session.report_curl_response(&curl_resp);
                    Ok(())
                })?;
                ResponseValue::new(
                    i32::from(curl_resp.status),
                    curl_resp.body,
                    i64::try_from(curl_resp.duration_ms).unwrap_or(i64::MAX),
                )
            }
            None => ResponseValue::stub(),
        };
        host.record(RecordedAction::WaitRequest { id: this.id });
        Ok(response)
    }
}
