//! `Content-Length` stdio framing for Debug Adapter Protocol messages.

use crate::dap::DapError;
use std::io;
use std::io::BufRead;
use std::io::Write;

const CONTENT_LENGTH_HEADER: &str = "content-length";

/// Reads a single `Content-Length`-framed JSON message from `reader`.
///
/// Returns `Ok(None)` on a clean EOF before any header line is read.
/// Header names are matched case-insensitively, extra headers are ignored,
/// and both `\r\n` and `\n` line endings are accepted.
///
/// # Errors
///
/// Returns [`DapError::Framing`] if headers are malformed or `Content-Length`
/// is missing/invalid, [`DapError::Disconnected`] on EOF mid-message, or
/// [`DapError::Io`] on underlying reader failures.
pub fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<String>, DapError> {
    let Some(content_length) = read_content_length(reader)? else {
        return Ok(None);
    };

    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body).map_err(|err| {
        if err.kind() == io::ErrorKind::UnexpectedEof {
            DapError::Disconnected
        } else {
            DapError::Io(err)
        }
    })?;

    let text = String::from_utf8(body)
        .map_err(|err| DapError::Framing(format!("DAP message body is not valid UTF-8: {err}")))?;
    Ok(Some(text))
}

/// Writes a single JSON message framed with `Content-Length` and flushes `writer`.
///
/// # Errors
///
/// Returns [`DapError::Io`] if writing or flushing fails.
pub fn write_message<W: Write>(writer: &mut W, json: &str) -> Result<(), DapError> {
    write!(writer, "Content-Length: {}\r\n\r\n{json}", json.len())?;
    writer.flush()?;
    Ok(())
}

fn read_content_length<R: BufRead>(reader: &mut R) -> Result<Option<usize>, DapError> {
    let mut line = String::new();
    let mut saw_header = false;
    let mut content_length: Option<usize> = None;

    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line)?;
        if bytes_read == 0 {
            if !saw_header {
                return Ok(None);
            }
            return Err(DapError::Disconnected);
        }

        saw_header = true;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }

        let Some((name, value)) = trimmed.split_once(':') else {
            return Err(DapError::Framing(format!(
                "malformed DAP header line: {trimmed:?}"
            )));
        };

        if name.trim().eq_ignore_ascii_case(CONTENT_LENGTH_HEADER) {
            let parsed = value.trim().parse::<usize>().map_err(|_| {
                DapError::Framing(format!("invalid Content-Length value: {:?}", value.trim()))
            })?;
            content_length = Some(parsed);
        }
    }

    content_length
        .ok_or_else(|| DapError::Framing("missing Content-Length header".to_string()))
        .map(Some)
}
