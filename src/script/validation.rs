use std::time::Duration;

use crate::script::BackendKind;
use crate::script::BreakLocation;
use crate::script::ScriptError;

/// Parses a `"file:line"` breakpoint location into a [`BreakLocation::FileLine`].
///
/// Splits from the right so paths containing colons (for example Windows drive letters)
/// preserve the file prefix. Requires a non-empty file path and a positive `u32` line number.
///
/// ```
/// use dbac::script::BreakLocation;
/// use dbac::script::parse_file_line;
///
/// let loc = parse_file_line("src/main.rs:42").unwrap();
/// assert_eq!(loc, BreakLocation::FileLine { file: "src/main.rs".into(), line: 42 });
/// ```
pub fn parse_file_line(spec: &str) -> Result<BreakLocation, ScriptError> {
    let Some((file, line_str)) = spec.rsplit_once(':') else {
        return Err(ScriptError::InvalidLocation {
            spec: spec.to_owned(),
            reason: "expected 'file:line' format".to_owned(),
        });
    };

    if file.trim().is_empty() {
        return Err(ScriptError::InvalidLocation {
            spec: spec.to_owned(),
            reason: "file path must not be empty".to_owned(),
        });
    }

    if line_str.is_empty() || !line_str.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(ScriptError::InvalidLocation {
            spec: spec.to_owned(),
            reason: format!("line '{line_str}' must be a positive integer"),
        });
    }

    let line = line_str
        .parse::<u32>()
        .map_err(|err| ScriptError::InvalidLocation {
            spec: spec.to_owned(),
            reason: format!("invalid line number: {err}"),
        })?;

    if line == 0 {
        return Err(ScriptError::InvalidLocation {
            spec: spec.to_owned(),
            reason: "line number must be >= 1".to_owned(),
        });
    }

    Ok(BreakLocation::FileLine {
        file: file.to_owned(),
        line,
    })
}

/// Validates a positive integer duration in milliseconds and converts it to a [`Duration`].
///
/// Rejects zero and negative values.
///
/// ```
/// use std::time::Duration;
/// use dbac::script::parse_duration_ms;
///
/// assert_eq!(parse_duration_ms(500).unwrap(), Duration::from_millis(500));
/// assert_eq!(parse_duration_ms(30_000).unwrap(), Duration::from_secs(30));
/// assert!(parse_duration_ms(0).is_err());
/// ```
pub fn parse_duration_ms(ms: i64) -> Result<Duration, ScriptError> {
    if ms <= 0 {
        return Err(ScriptError::InvalidDuration {
            value: ms,
            reason: "must be greater than zero".to_owned(),
        });
    }

    Ok(Duration::from_millis(ms as u64))
}

/// Parses a debugger backend name (`"lldb"` or `"gdb"`).
///
/// ```
/// use dbac::script::BackendKind;
/// use dbac::script::parse_backend;
///
/// assert_eq!(parse_backend("lldb").unwrap(), BackendKind::Lldb);
/// assert_eq!(parse_backend("gdb").unwrap(), BackendKind::Gdb);
/// ```
pub fn parse_backend(name: &str) -> Result<BackendKind, ScriptError> {
    match name {
        "lldb" => Ok(BackendKind::Lldb),
        "gdb" => Ok(BackendKind::Gdb),
        _ => Err(ScriptError::UnknownBackend {
            name: name.to_owned(),
        }),
    }
}
