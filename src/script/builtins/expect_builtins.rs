use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::none::NoneType;

use crate::script::RecordedAction;
use crate::script::builtins::context::host_from_eval;

#[starlark_module]
pub(crate) fn register_expect_builtins(builder: &mut GlobalsBuilder) {
    fn expect(
        cond: bool,
        #[starlark(default = "")] message: &str,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let host = host_from_eval(eval)?;
        host.record(RecordedAction::Expect {
            condition: cond,
            message: message.to_owned(),
        });
        Ok(NoneType)
    }
}
