use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::AllocDict;
use starlark::values::none::NoneOr;
use starlark::values::none::NoneType;

use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::script::builtins::context::host_from_eval;
use crate::script::values::FrameValue;

#[starlark_module]
pub(crate) fn register_frame_builtins(builder: &mut GlobalsBuilder) {
    fn stack(
        #[starlark(default = NoneOr::None)] limit: NoneOr<i32>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<Vec<FrameValue>> {
        let parsed_limit = parse_optional_limit("stack", limit)?;
        let host = host_from_eval(eval)?;
        let live_frames = host.with_live_session(|session| session.stack(parsed_limit))?;
        host.record(RecordedAction::Stack {
            limit: parsed_limit,
        });

        let frames = match live_frames {
            Some(items) => items.into_iter().map(FrameValue::from_frame_info).collect(),
            None => vec![FrameValue::stub(0)],
        };
        Ok(frames)
    }

    fn show_stack(
        #[starlark(default = NoneOr::None)] limit: NoneOr<i32>,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let parsed_limit = parse_optional_limit("show_stack", limit)?;
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.show_stack(parsed_limit))?;
        host.record(RecordedAction::ShowStack {
            limit: parsed_limit,
        });
        Ok(NoneType)
    }

    fn select_frame<'v>(
        frame: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<FrameValue> {
        let index = parse_frame_index(frame)?;
        let host = host_from_eval(eval)?;
        let live_frame = host.with_live_session(|session| session.select_frame(index))?;
        host.record(RecordedAction::SelectFrame { index });

        let selected = match live_frame {
            Some(info) => FrameValue::from_frame_info(info),
            None => FrameValue::stub(index),
        };
        Ok(selected)
    }

    fn locals(
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<AllocDict<Vec<(String, String)>>> {
        let host = host_from_eval(eval)?;
        let live_locals = host.with_live_session(|session| session.locals())?;
        host.record(RecordedAction::Locals);
        Ok(AllocDict(live_locals.unwrap_or_default()))
    }

    fn args(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<AllocDict<Vec<(String, String)>>> {
        let host = host_from_eval(eval)?;
        let live_args = host.with_live_session(|session| session.args())?;
        host.record(RecordedAction::Args);
        Ok(AllocDict(live_args.unwrap_or_default()))
    }

    fn show_args(eval: &mut Evaluator<'_, '_, '_>) -> anyhow::Result<NoneType> {
        let host = host_from_eval(eval)?;
        host.with_live_session(|session| session.show_args())?;
        host.record(RecordedAction::ShowArgs);
        Ok(NoneType)
    }
}

fn parse_optional_limit(
    builtin: &'static str,
    limit: NoneOr<i32>,
) -> Result<Option<u32>, ScriptError> {
    let Some(raw) = limit.into_option() else {
        return Ok(None);
    };
    if raw <= 0 {
        return Err(ScriptError::InvalidArgument {
            builtin,
            message: format!("limit must be greater than zero, got {raw}"),
        });
    }
    Ok(Some(raw as u32))
}

fn parse_frame_index(value: Value<'_>) -> Result<usize, ScriptError> {
    use starlark::values::ValueLike;

    if let Some(frame) = value.downcast_ref::<FrameValue>() {
        return Ok(frame.index());
    }
    if let Some(raw_index) = value.unpack_i32() {
        if raw_index < 0 {
            return Err(ScriptError::InvalidArgument {
                builtin: "select_frame",
                message: format!("frame index must be non-negative, got {raw_index}"),
            });
        }
        return Ok(raw_index as usize);
    }
    Err(ScriptError::InvalidArgument {
        builtin: "select_frame",
        message: "expected a non-negative integer index or a Frame value".to_owned(),
    })
}
