use std::fmt;
use std::time::Duration;

use crate::script::BreakLocation;
use crate::script::StepKind;
use crate::script::TargetSpec;
use crate::script::format_duration;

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
    Run,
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
    Step(StepKind),
    LastReturn,
    Resume,
    Curl {
        args: Vec<String>,
    },
    WaitRequest {
        id: usize,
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
            Self::Run => f.write_str("run()"),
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
                    write!(f, "timeout={}", format_duration(*dur))?;
                }
                f.write_str(")")
            }
            Self::WaitHttp { url, timeout } => match timeout {
                Some(dur) => write!(f, "wait_http({url}, timeout={})", format_duration(*dur)),
                None => write!(f, "wait_http({url})"),
            },
            Self::Sleep { duration } => write!(f, "sleep({})", format_duration(*duration)),
            Self::Show { expr } => write!(f, "show({expr})"),
            Self::Value { expr } => write!(f, "value({expr})"),
            Self::ShowLocals => f.write_str("show_locals()"),
            Self::Step(kind) => write!(f, "{kind}()"),
            Self::LastReturn => f.write_str("last_return()"),
            Self::Resume => f.write_str("resume()"),
            Self::Curl { args } => write!(f, "curl({args:?})"),
            Self::WaitRequest { id } => write!(f, "request[{id}].wait()"),
            Self::Expect { condition, message } if message.is_empty() => {
                write!(f, "expect({condition})")
            }
            Self::Expect { condition, message } => write!(f, "expect({condition}, {message:?})"),
        }
    }
}
