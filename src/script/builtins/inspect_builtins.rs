use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::none::NoneType;

use crate::script::RecordedAction;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;

#[starlark_module]
pub(crate) fn register_inspect_builtins(builder: &mut GlobalsBuilder) {
    fn show(expr: &str, eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        require_non_empty("show", "expr", expr)?;
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.show(expr))?;
        host.record(RecordedAction::Show {
            expr: expr.to_owned(),
        });
        Ok(NoneType)
    }

    fn value(expr: &str, eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<String> {
        require_non_empty("value", "expr", expr)?;
        let host = host_from_eval(eval)?;
        let live_value = host.with_live_session(|session| session.value(expr))?;
        host.record(RecordedAction::Value {
            expr: expr.to_owned(),
        });
        Ok(live_value.unwrap_or_else(|| format!("<stub:{expr}>")))
    }

    fn show_locals(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.show_locals())?;
        host.record(RecordedAction::ShowLocals);
        Ok(NoneType)
    }

    fn last_return(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<String> {
        let host = host_from_eval(eval)?;
        let live_value = host.with_live_session(|session| {
            Ok(session.last_return().unwrap_or_default().to_owned())
        })?;
        host.record(RecordedAction::LastReturn);
        Ok(live_value.unwrap_or_else(|| "<stub:return>".to_owned()))
    }
}
