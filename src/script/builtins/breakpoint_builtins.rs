use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::none::NoneOr;
use starlark::values::none::NoneType;

use crate::script::BreakLocation;
use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;
use crate::script::parse_duration_ms;
use crate::script::parse_file_line;
use crate::script::values::StopValue;

#[starlark_module]
pub(crate) fn register_breakpoint_builtins(builder: &mut GlobalsBuilder) {
    fn breakpoint(
        #[starlark(default = NoneOr::None)] location: NoneOr<&str>,
        #[starlark(default = NoneOr::None)] function: NoneOr<&str>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let break_location = match (location.into_option(), function.into_option()) {
            (Some(loc), None) => parse_file_line(loc)?,
            (None, Some(name)) => {
                let valid = require_non_empty("breakpoint", "function", name)?;
                BreakLocation::Function(valid.to_owned())
            }
            (Some(_), Some(_)) => {
                return Err(ScriptError::InvalidArgument {
                    builtin: "breakpoint",
                    message: "specify either location or function, not both".to_owned(),
                }
                .into());
            }
            (None, None) => {
                return Err(ScriptError::InvalidArgument {
                    builtin: "breakpoint",
                    message: "specify either location ('file:line') or function".to_owned(),
                }
                .into());
            }
        };

        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.add_breakpoint(break_location.clone()))?;
        host.record(RecordedAction::Breakpoint(break_location));
        Ok(NoneType)
    }

    fn wait_break(
        #[starlark(default = NoneOr::None)] location: NoneOr<&str>,
        #[starlark(default = NoneOr::None)] timeout_ms: NoneOr<i32>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<StopValue> {
        let parsed_location = match location.into_option() {
            Some(loc) => Some(parse_file_line(loc)?),
            None => None,
        };
        let parsed_timeout = match timeout_ms.into_option() {
            Some(raw) => Some(parse_duration_ms(i64::from(raw))?),
            None => None,
        };

        let host = host_from_eval(eval)?;
        let live_stop = host.with_live_session(|session| {
            session.wait_break(parsed_location.as_ref(), parsed_timeout)
        })?;

        let stop = match live_stop {
            Some(info) => StopValue::new(info.file, info.line, info.function),
            None => match parsed_location.as_ref() {
                Some(BreakLocation::FileLine { file, line }) => {
                    StopValue::new(file.clone(), *line, "<stub>".to_owned())
                }
                _ => StopValue::new("<stub>".to_owned(), 0, "<stub>".to_owned()),
            },
        };

        host.record(RecordedAction::WaitBreak {
            location: parsed_location,
            timeout: parsed_timeout,
        });
        Ok(stop)
    }
}
