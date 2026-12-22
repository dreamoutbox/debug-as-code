use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::none::NoneOr;

use crate::script::RecordedAction;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;

#[starlark_module]
pub(crate) fn register_env_builtins(builder: &mut GlobalsBuilder) {
    fn env(
        name: &str,
        #[starlark(default = NoneOr::None)] default: NoneOr<&str>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<String> {
        require_non_empty("env", "name", name)?;
        let host = host_from_eval(eval)?;
        let default_opt = default.into_option();
        let return_value = match default_opt {
            Some(value) => value.to_owned(),
            None => format!("<env:{name}>"),
        };
        host.record(RecordedAction::Env {
            name: name.to_owned(),
            default: default_opt.map(str::to_owned),
        });
        Ok(return_value)
    }

    fn secret_env(name: &str, eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<String> {
        require_non_empty("secret_env", "name", name)?;
        let host = host_from_eval(eval)?;
        host.record(RecordedAction::SecretEnv {
            name: name.to_owned(),
        });
        Ok("****".to_owned())
    }
}
