use std::collections::BTreeMap;

use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::UnpackDictEntries;
use starlark::values::list::UnpackList;
use starlark::values::none::NoneOr;
use starlark::values::none::NoneType;

use crate::script::RecordedAction;
use crate::script::TargetSpec;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;
use crate::script::parse_backend;
use crate::script::parse_duration_ms;

#[starlark_module]
pub(crate) fn register_target_builtins(builder: &mut GlobalsBuilder) {
    fn target(
        program: &str,
        #[starlark(default = UnpackList::default())] args: UnpackList<String>,
        #[starlark(default = UnpackDictEntries::default())] env: UnpackDictEntries<String, String>,
        #[starlark(default = NoneOr::None)] cwd: NoneOr<&str>,
        #[starlark(default = "lldb")] backend: &str,
        #[starlark(default = 30_000)] timeout_ms: i32,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        require_non_empty("target", "program", program)?;
        let parsed_backend = parse_backend(backend)?;
        let parsed_timeout = parse_duration_ms(i64::from(timeout_ms))?;
        let cwd_owned = match cwd.into_option() {
            Some(path) => Some(require_non_empty("target", "cwd", path)?.to_owned()),
            None => None,
        };

        let host = host_from_eval(eval)?;
        let effective_backend = host.backend_override().unwrap_or(parsed_backend);
        let env_map: BTreeMap<String, String> = env.entries.into_iter().collect();
        let spec = TargetSpec {
            program: program.to_owned(),
            args: args.items,
            env: env_map,
            cwd: cwd_owned,
            backend: effective_backend,
            timeout: parsed_timeout,
        };

        host.with_live_session(|session| session.set_target(spec.clone()))?;
        host.record(RecordedAction::Target(spec));
        Ok(NoneType)
    }

    fn start(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.start())?;
        host.record(RecordedAction::Start);
        Ok(NoneType)
    }

    fn stop(
        #[starlark(default = false)] kill: bool,
        #[starlark(default = NoneOr::None)] timeout_ms: NoneOr<i32>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let parsed_timeout = match timeout_ms.into_option() {
            Some(raw) => Some(parse_duration_ms(i64::from(raw))?),
            None => None,
        };
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.stop(kill, parsed_timeout))?;
        host.record(RecordedAction::Stop {
            kill,
            timeout: parsed_timeout,
        });
        Ok(NoneType)
    }

    fn resume(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.resume())?;
        host.record(RecordedAction::Resume);
        Ok(NoneType)
    }
}
