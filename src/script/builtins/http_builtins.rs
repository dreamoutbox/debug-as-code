use std::collections::BTreeMap;

use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::UnpackDictEntries;
use starlark::values::list::UnpackList;
use starlark::values::none::NoneOr;
use starlark::values::none::NoneType;

use crate::http::CurlBody;
use crate::http::CurlRequest;
use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::script::builtins::context::host_from_eval;
use crate::script::builtins::context::require_non_empty;
use crate::script::parse_duration_ms;
use crate::script::values::RequestValue;

#[starlark_module]
pub(crate) fn register_http_builtins(builder: &mut GlobalsBuilder) {
    #[allow(clippy::too_many_arguments)]
    fn curl<'v>(
        url: &str,
        #[starlark(default = "GET")] method: &str,
        #[starlark(default = UnpackDictEntries::default())] headers: UnpackDictEntries<
            String,
            String,
        >,
        #[starlark(default = NoneOr::None)] body_json: NoneOr<Value<'v>>,
        #[starlark(default = NoneOr::None)] body_text: NoneOr<&str>,
        #[starlark(default = NoneOr::None)] files: NoneOr<UnpackList<String>>,
        #[starlark(default = NoneOr::None)] auth: NoneOr<&str>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<RequestValue> {
        let valid_url = require_non_empty("curl", "url", url)?;
        let valid_method = require_non_empty("curl", "method", method)?;
        let valid_auth = match auth.into_option() {
            Some(raw) => Some(require_non_empty("curl", "auth", raw)?.to_owned()),
            None => None,
        };

        let header_map = validate_headers(headers.entries)?;
        let body = build_curl_body(body_json, body_text, files)?;

        let request = CurlRequest {
            url: valid_url.to_owned(),
            method: valid_method.to_owned(),
            headers: header_map,
            body,
            auth: valid_auth,
        };

        let host = host_from_eval(eval)?;
        let id = host.allocate_request_id();
        let live = host.with_live_session(|session| session.spawn_curl(&request))?;
        host.record(RecordedAction::Curl(request));

        let handle = match live {
            Some((curl_handle, timeout)) => RequestValue::live(id, curl_handle, timeout),
            None => RequestValue::new(id),
        };
        Ok(handle)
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

fn validate_headers(
    entries: Vec<(String, String)>,
) -> Result<BTreeMap<String, String>, ScriptError> {
    let mut map = BTreeMap::new();
    for (key, value) in entries {
        if key.trim().is_empty() {
            return Err(ScriptError::InvalidArgument {
                builtin: "curl",
                message: "header name must not be empty".to_owned(),
            });
        }
        if key.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
            return Err(ScriptError::InvalidArgument {
                builtin: "curl",
                message: "header names and values must not contain CR or LF".to_owned(),
            });
        }
        map.insert(key, value);
    }
    Ok(map)
}

fn build_curl_body(
    body_json: NoneOr<Value<'_>>,
    body_text: NoneOr<&str>,
    files: NoneOr<UnpackList<String>>,
) -> Result<Option<CurlBody>, ScriptError> {
    let json_opt = body_json.into_option();
    let text_opt = body_text.into_option();
    let files_opt = files.into_option();

    let count = usize::from(json_opt.is_some())
        + usize::from(text_opt.is_some())
        + usize::from(files_opt.is_some());
    if count > 1 {
        return Err(ScriptError::InvalidArgument {
            builtin: "curl",
            message: "specify at most one of body_json, body_text, or files".to_owned(),
        });
    }

    if let Some(val) = json_opt {
        let serialized = val.to_json().map_err(|err| ScriptError::InvalidArgument {
            builtin: "curl",
            message: format!("body_json is not JSON-serializable: {err}"),
        })?;
        return Ok(Some(CurlBody::Json(serialized)));
    }
    if let Some(text) = text_opt {
        return Ok(Some(CurlBody::Text(text.to_owned())));
    }
    if let Some(file_list) = files_opt {
        if file_list.items.is_empty() {
            return Err(ScriptError::InvalidArgument {
                builtin: "curl",
                message: "files list must not be empty".to_owned(),
            });
        }
        for entry in &file_list.items {
            if entry.trim().is_empty() {
                return Err(ScriptError::InvalidArgument {
                    builtin: "curl",
                    message: "files entries must not be empty".to_owned(),
                });
            }
        }
        return Ok(Some(CurlBody::Files(file_list.items)));
    }
    Ok(None)
}
