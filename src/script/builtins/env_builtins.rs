use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::none::NoneOr;

use crate::script::HostMode;
use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;
use crate::vars::VarsError;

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
        let return_value = match host.mode() {
            HostMode::Check => host
                .vars()
                .try_get(name)
                .map(str::to_owned)
                .or_else(|| default_opt.map(str::to_owned))
                .unwrap_or_else(|| format!("<env:{name}>")),
            HostMode::Live => host
                .vars()
                .get(name, default_opt)
                .map_err(ScriptError::from)?,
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
        let return_value = match host.mode() {
            HostMode::Check => match host.vars().get_secret(name) {
                Ok(value) => value,
                Err(VarsError::MissingEnvVar { .. }) => "****".to_owned(),
            },
            HostMode::Live => host.vars().get_secret(name).map_err(ScriptError::from)?,
        };
        host.record(RecordedAction::SecretEnv {
            name: name.to_owned(),
        });
        Ok(return_value)
    }
}
