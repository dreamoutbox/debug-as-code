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

/// Parses a duration string with `ms`, `s`, or `m` suffix into a [`Duration`].
///
/// Rejects empty strings, zero values, negative values, fractional values, and unknown suffixes.
///
/// ```
/// use std::time::Duration;
/// use dbac::script::parse_duration;
///
/// assert_eq!(parse_duration("500ms").unwrap(), Duration::from_millis(500));
/// assert_eq!(parse_duration("30s").unwrap(), Duration::from_secs(30));
/// assert_eq!(parse_duration("2m").unwrap(), Duration::from_secs(120));
/// ```
pub fn parse_duration(spec: &str) -> Result<Duration, ScriptError> {
    if spec.is_empty() {
        return Err(ScriptError::InvalidDuration {
            spec: spec.to_owned(),
            reason: "must not be empty".to_owned(),
        });
    }

    // Check "ms" before "s"/"m" because "ms" ends with 's'.
    let (digits, unit_ms): (&str, u64) = if let Some(prefix) = spec.strip_suffix("ms") {
        (prefix, 1)
    } else if let Some(prefix) = spec.strip_suffix('s') {
        (prefix, 1_000)
    } else if let Some(prefix) = spec.strip_suffix('m') {
        (prefix, 60_000)
    } else {
        return Err(ScriptError::InvalidDuration {
            spec: spec.to_owned(),
            reason: "unknown or missing unit suffix".to_owned(),
        });
    };

    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(ScriptError::InvalidDuration {
            spec: spec.to_owned(),
            reason: "amount must be a positive integer".to_owned(),
        });
    }

    let amount = digits
        .parse::<u64>()
        .map_err(|err| ScriptError::InvalidDuration {
            spec: spec.to_owned(),
            reason: format!("amount out of range: {err}"),
        })?;

    if amount == 0 {
        return Err(ScriptError::InvalidDuration {
            spec: spec.to_owned(),
            reason: "duration must be greater than zero".to_owned(),
        });
    }

    let millis = amount
        .checked_mul(unit_ms)
        .ok_or_else(|| ScriptError::InvalidDuration {
            spec: spec.to_owned(),
            reason: "duration overflows supported range".to_owned(),
        })?;

    Ok(Duration::from_millis(millis))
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

/// Formats a [`Duration`] concisely using the largest exact unit among `m`, `s`, and `ms`.
#[must_use]
pub(crate) fn format_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis > 0 && millis.is_multiple_of(60_000) {
        format!("{}m", millis / 60_000)
    } else if millis > 0 && millis.is_multiple_of(1_000) {
        format!("{}s", millis / 1_000)
    } else {
        format!("{millis}ms")
    }
}
