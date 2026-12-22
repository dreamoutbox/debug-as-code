use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::none::NoneType;

use crate::script::RecordedAction;
use crate::script::StepKind;
use crate::script::builtins::context::host_from_eval;

#[starlark_module]
pub(crate) fn register_step_builtins(builder: &mut GlobalsBuilder) {
    fn step_over(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.step(StepKind::Over))?;
        host.record(RecordedAction::Step(StepKind::Over));
        Ok(NoneType)
    }

    fn step_into(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.step(StepKind::Into))?;
        host.record(RecordedAction::Step(StepKind::Into));
        Ok(NoneType)
    }

    fn step_out(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<String> {
        let host = host_from_eval(eval)?;
        let live_ret = host.with_live_session(|session| session.step_out())?;
        host.record(RecordedAction::Step(StepKind::Out));
        Ok(live_ret
            .map(Option::unwrap_or_default)
            .unwrap_or_else(|| "<stub:return>".to_owned()))
    }
}
