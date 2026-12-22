use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::list::UnpackList;
use starlark::values::none::NoneOr;
use starlark::values::none::NoneType;

use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;
use crate::script::parse_duration_ms;
use crate::script::values::RequestValue;

#[starlark_module]
pub(crate) fn register_http_builtins(builder: &mut GlobalsBuilder) {
    fn curl(
        args: UnpackList<String>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<RequestValue> {
        if args.items.is_empty() {
            return Err(ScriptError::InvalidArgument {
                builtin: "curl",
                message: "args list must not be empty".to_owned(),
            }
            .into());
        }

        let host = host_from_eval(eval)?;
        let id = host.allocate_request_id();
        let live = host.with_live_session(|session| session.spawn_curl(&args.items))?;
        host.record(RecordedAction::Curl { args: args.items });

        let request = match live {
            Some((handle, timeout)) => RequestValue::live(id, handle, timeout),
            None => RequestValue::new(id),
        };
        Ok(request)
    }

    fn wait_http(
        url: &str,
        #[starlark(default = NoneOr::None)] timeout_ms: NoneOr<i32>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        require_non_empty("wait_http", "url", url)?;
        let parsed_timeout = match timeout_ms.into_option() {
            Some(raw) => Some(parse_duration_ms(i64::from(raw))?),
            None => None,
        };

        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.wait_http(url, parsed_timeout))?;
        host.record(RecordedAction::WaitHttp {
            url: url.to_owned(),
            timeout: parsed_timeout,
        });
        Ok(NoneType)
    }

    fn sleep(duration_ms: i32, eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        let parsed_duration = parse_duration_ms(i64::from(duration_ms))?;
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.sleep(parsed_duration))?;
        host.record(RecordedAction::Sleep {
            duration: parsed_duration,
        });
        Ok(NoneType)
    }
}
