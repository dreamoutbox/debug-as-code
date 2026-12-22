use crate::http::HttpError;
use crate::http::parse_curl_output;

#[test]
fn parses_json_body_and_status() {
    let sentinel = "__DBAC_SENTINEL__";
    let mut output = br#"{"ok":true,"token":"abc"}"#.to_vec();
    output.extend_from_slice(format!("\n{sentinel}200\n").as_bytes());

    let (status, body) = parse_curl_output(&output, sentinel).expect("valid curl output");
    assert_eq!(status, 200);
    assert_eq!(body, r#"{"ok":true,"token":"abc"}"#);
}

#[test]
fn parses_empty_body_and_status() {
    let sentinel = "__DBAC_SENTINEL__";
    let raw = format!("\n{sentinel}204\n");

    let (status, body) = parse_curl_output(raw.as_bytes(), sentinel).expect("valid empty body");
    assert_eq!(status, 204);
    assert_eq!(body, "");
}

#[test]
fn preserves_trailing_newline_in_body() {
    let sentinel = "__DBAC_SENTINEL__";
    let raw = format!("line1\nline2\n\n{sentinel}201\n");

    let (status, body) = parse_curl_output(raw.as_bytes(), sentinel).expect("valid multiline body");
    assert_eq!(status, 201);
    assert_eq!(body, "line1\nline2\n");
}

#[test]
fn uses_last_sentinel_if_body_contains_sentinel_text() {
    let sentinel = "__DBAC_SENTINEL__";
    let raw = format!("echo {sentinel}999\n{sentinel}401\n");

    let (status, body) = parse_curl_output(raw.as_bytes(), sentinel).expect("should use last");
    assert_eq!(status, 401);
    assert_eq!(body, format!("echo {sentinel}999"));
}

#[test]
fn rejects_missing_sentinel_or_invalid_status() {
    let sentinel = "__DBAC_SENTINEL__";

    assert!(matches!(
        parse_curl_output(b"plain body without sentinel", sentinel),
        Err(HttpError::InvalidStatus { .. })
    ));

    let bad_code = format!("\n{sentinel}abc\n");
    assert!(matches!(
        parse_curl_output(bad_code.as_bytes(), sentinel),
        Err(HttpError::InvalidStatus { .. })
    ));

    let zero_code = format!("\n{sentinel}000\n");
    assert!(matches!(
        parse_curl_output(zero_code.as_bytes(), sentinel),
        Err(HttpError::InvalidStatus { .. })
    ));
}
