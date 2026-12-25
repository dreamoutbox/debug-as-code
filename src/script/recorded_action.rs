use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::http::CurlBody;
use crate::http::CurlRequest;
use crate::script::BreakLocation;
use crate::script::StepKind;
use crate::script::TargetSpec;

/// Action recorded while evaluating a script against stub builtins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordedAction {
    Env {
        name: String,
        default: Option<String>,
    },
    SecretEnv {
        name: String,
    },
    Target(TargetSpec),
    Breakpoint(BreakLocation),
    Start,
    Stop {
        kill: bool,
        timeout: Option<Duration>,
    },
    WaitBreak {
        location: Option<BreakLocation>,
        timeout: Option<Duration>,
    },
    WaitHttp {
        url: String,
        timeout: Option<Duration>,
    },
    Sleep {
        duration: Duration,
    },
    Show {
        expr: String,
    },
    Value {
        expr: String,
    },
    ShowLocals,
    Stack {
        limit: Option<u32>,
    },
    ShowStack {
        limit: Option<u32>,
    },
    SelectFrame {
        index: usize,
    },
    Locals,
    Args,
    ShowArgs,
    Step(StepKind),
    LastReturn,
    Resume,
    Curl(CurlRequest),
    WaitRequest {
        id: usize,
    },
    Shell {
        cmd: String,
        cwd: Option<String>,
        env: BTreeMap<String, String>,
        timeout: Option<Duration>,
        check: bool,
    },
    Expect {
        condition: bool,
        message: String,
    },
}

impl fmt::Display for RecordedAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Env {
                name,
                default: Some(default),
            } => write!(f, "env({name}, default={default})"),
            Self::Env {
                name,
                default: None,
            } => write!(f, "env({name})"),
            Self::SecretEnv { name } => write!(f, "secret_env({name})"),
            Self::Target(spec) => write!(f, "{spec}"),
            Self::Breakpoint(loc) => write!(f, "breakpoint({loc})"),
            Self::Start => f.write_str("start()"),
            Self::Stop { kill, timeout } => {
                f.write_str("stop(")?;
                let mut wrote_arg = false;
                if *kill {
                    f.write_str("kill=true")?;
                    wrote_arg = true;
                }
                if let Some(dur) = timeout {
                    if wrote_arg {
                        f.write_str(", ")?;
                    }
                    write!(f, "timeout_ms={}", dur.as_millis())?;
                }
                f.write_str(")")
            }
            Self::WaitBreak { location, timeout } => {
                f.write_str("wait_break(")?;
                let mut wrote_arg = false;
                if let Some(loc) = location.as_ref() {
                    write!(f, "{loc}")?;
                    wrote_arg = true;
                }
                if let Some(dur) = timeout {
                    if wrote_arg {
                        f.write_str(", ")?;
                    }
                    write!(f, "timeout_ms={}", dur.as_millis())?;
                }
                f.write_str(")")
            }
            Self::WaitHttp { url, timeout } => match timeout {
                Some(dur) => write!(f, "wait_http({url}, timeout_ms={})", dur.as_millis()),
                None => write!(f, "wait_http({url})"),
            },
            Self::Sleep { duration } => write!(f, "sleep({})", duration.as_millis()),
            Self::Show { expr } => write!(f, "show({expr})"),
            Self::Value { expr } => write!(f, "value({expr})"),
            Self::ShowLocals => f.write_str("show_locals()"),
            Self::Stack { limit: Some(n) } => write!(f, "stack(limit={n})"),
            Self::Stack { limit: None } => f.write_str("stack()"),
            Self::ShowStack { limit: Some(n) } => write!(f, "show_stack(limit={n})"),
            Self::ShowStack { limit: None } => f.write_str("show_stack()"),
            Self::SelectFrame { index } => write!(f, "select_frame({index})"),
            Self::Locals => f.write_str("locals()"),
            Self::Args => f.write_str("args()"),
            Self::ShowArgs => f.write_str("show_args()"),
            Self::Step(kind) => write!(f, "{kind}()"),
            Self::LastReturn => f.write_str("last_return()"),
            Self::Resume => f.write_str("resume()"),
            Self::Curl(request) => write_curl_action(f, request),
            Self::WaitRequest { id } => write!(f, "request[{id}].wait()"),
            Self::Shell {
                cmd,
                cwd,
                env,
                timeout,
                check,
            } => {
                write!(f, "shell({cmd:?}")?;
                if let Some(cwd_path) = cwd.as_deref() {
                    write!(f, ", cwd={cwd_path}")?;
                }
                if !env.is_empty() {
                    write!(f, ", env={env:?}")?;
                }
                if let Some(dur) = timeout {
                    write!(f, ", timeout_ms={}", dur.as_millis())?;
                }
                if !check {
                    f.write_str(", check=false")?;
                }
                f.write_str(")")
            }
            Self::Expect { condition, message } if message.is_empty() => {
                write!(f, "expect({condition})")
            }
            Self::Expect { condition, message } => write!(f, "expect({condition}, {message:?})"),
        }
    }
}

fn write_curl_action(f: &mut fmt::Formatter<'_>, request: &CurlRequest) -> fmt::Result {
    write!(f, "curl(url={:?}, method={:?}", request.url, request.method)?;
    if !request.headers.is_empty() {
        write!(f, ", headers={:?}", request.headers)?;
    }
    if let Some(auth) = request.auth.as_deref() {
        write!(f, ", auth={auth:?}")?;
    }
    match request.body.as_ref() {
        Some(CurlBody::Json(json)) => write!(f, ", body_json={json}")?,
        Some(CurlBody::Text(text)) => write!(f, ", body_text={text:?}")?,
        Some(CurlBody::Files(files)) => write!(f, ", files={files:?}")?,
        None => {}
    }
    f.write_str(")")
}
