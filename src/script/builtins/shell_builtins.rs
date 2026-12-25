use std::collections::BTreeMap;

use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::UnpackDictEntries;
use starlark::values::none::NoneOr;

use crate::script::RecordedAction;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;
use crate::script::parse_duration_ms;
use crate::script::values::ShellResultValue;

#[starlark_module]
pub(crate) fn register_shell_builtins(builder: &mut GlobalsBuilder) {
    fn shell(
        cmd: &str,
        #[starlark(default = NoneOr::None)] cwd: NoneOr<&str>,
        #[starlark(default = UnpackDictEntries::default())] env: UnpackDictEntries<String, String>,
        #[starlark(default = NoneOr::None)] timeout_ms: NoneOr<i32>,
        #[starlark(default = true)] check: bool,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<ShellResultValue> {
        require_non_empty("shell", "cmd", cmd)?;
        let cwd_owned = match cwd.into_option() {
            Some(path) => Some(require_non_empty("shell", "cwd", path)?.to_owned()),
            None => None,
        };
        let parsed_timeout = match timeout_ms.into_option() {
            Some(raw) => Some(parse_duration_ms(i64::from(raw))?),
            None => None,
        };
        let env_map: BTreeMap<String, String> = env.entries.into_iter().collect();

        let host = host_from_eval(eval)?;
        let live = host.with_live_session(|session| {
            session.run_shell(cmd, cwd_owned.as_deref(), &env_map, parsed_timeout, check)
        })?;
        host.record(RecordedAction::Shell {
            cmd: cmd.to_owned(),
            cwd: cwd_owned,
            env: env_map,
            timeout: parsed_timeout,
            check,
        });

        let result_value = match live {
            Some(result) => ShellResultValue::new(
                result.exit_code,
                result.stdout,
                result.stderr,
                i64::try_from(result.duration_ms).unwrap_or(i64::MAX),
            ),
            None => ShellResultValue::stub(),
        };
        Ok(result_value)
    }
}
