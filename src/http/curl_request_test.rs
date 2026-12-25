use std::collections::BTreeMap;
use std::path::Path;

use crate::http::CurlBody;
use crate::http::CurlRequest;

#[test]
fn default_get_request_produces_method_and_url() {
    let req = CurlRequest {
        url: "http://127.0.0.1:8080/health".to_owned(),
        method: "GET".to_owned(),
        headers: BTreeMap::new(),
        body: None,
        auth: None,
    };

    assert_eq!(
        req.to_curl_args(Path::new(".")),
        vec!["-X", "GET", "http://127.0.0.1:8080/health"]
    );
}

#[test]
fn json_body_adds_default_content_type_and_preserves_headers_and_auth() {
    let req = CurlRequest {
        url: "http://127.0.0.1:8080/login".to_owned(),
        method: "POST".to_owned(),
        headers: BTreeMap::from([("X-Trace".to_owned(), "abc".to_owned())]),
        body: Some(CurlBody::Json(r#"{"user":"alice"}"#.to_owned())),
        auth: Some("admin:secret".to_owned()),
    };

    assert_eq!(
        req.to_curl_args(Path::new(".")),
        vec![
            "-X",
            "POST",
            "-H",
            "X-Trace: abc",
            "-u",
            "admin:secret",
            "-H",
            "Content-Type: application/json",
            "--data-raw",
            r#"{"user":"alice"}"#,
            "http://127.0.0.1:8080/login",
        ]
    );
}

#[test]
fn json_body_respects_custom_content_type_case_insensitively() {
    let req = CurlRequest {
        url: "http://127.0.0.1:8080/items".to_owned(),
        method: "POST".to_owned(),
        headers: BTreeMap::from([(
            "content-type".to_owned(),
            "application/merge-patch+json".to_owned(),
        )]),
        body: Some(CurlBody::Json("{}".to_owned())),
        auth: None,
    };

    let args = req.to_curl_args(Path::new("."));
    let content_type_count = args
        .iter()
        .filter(|arg| arg.to_ascii_lowercase().starts_with("content-type:"))
        .count();
    assert_eq!(content_type_count, 1, "unexpected args: {args:?}");
    assert!(args.contains(&"content-type: application/merge-patch+json".to_owned()));
}

#[test]
fn text_body_uses_data_raw_for_leading_at_sign() {
    let req = CurlRequest {
        url: "http://127.0.0.1:8080/echo".to_owned(),
        method: "POST".to_owned(),
        headers: BTreeMap::new(),
        body: Some(CurlBody::Text("@literal-not-a-file".to_owned())),
        auth: None,
    };

    assert_eq!(
        req.to_curl_args(Path::new(".")),
        vec![
            "-X",
            "POST",
            "--data-raw",
            "@literal-not-a-file",
            "http://127.0.0.1:8080/echo",
        ]
    );
}

#[test]
fn files_format_bare_and_named_entries_and_resolve_relative_paths() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock before unix epoch")
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("dbac_curl_req_test_{}_{nanos}", std::process::id()));
    let docs_dir = dir.join("docs");
    std::fs::create_dir_all(&docs_dir).expect("create docs temp dir");
    let file_a = dir.join("a.jpg");
    let file_b = docs_dir.join("b.pdf");
    std::fs::write(&file_a, b"jpg").expect("write a.jpg");
    std::fs::write(&file_b, b"pdf").expect("write docs/b.pdf");

    let canon_a = file_a.canonicalize().expect("canonical a.jpg");
    let canon_b = file_b.canonicalize().expect("canonical docs/b.pdf");

    let req = CurlRequest {
        url: "http://127.0.0.1:8080/upload".to_owned(),
        method: "POST".to_owned(),
        headers: BTreeMap::new(),
        body: Some(CurlBody::Files(vec![
            "a.jpg".to_owned(),
            "doc=@docs/b.pdf;type=application/pdf".to_owned(),
            "note=plain-value".to_owned(),
            "/abs/c.png".to_owned(),
        ])),
        auth: None,
    };

    let args = req.to_curl_args(&dir);
    let _ = std::fs::remove_dir_all(&dir); // Best-effort cleanup of temp test directory.

    assert_eq!(
        args,
        vec![
            "-X",
            "POST",
            "-F",
            &format!("file1=@{}", canon_a.to_string_lossy()),
            "-F",
            &format!("doc=@{};type=application/pdf", canon_b.to_string_lossy()),
            "-F",
            "note=plain-value",
            "-F",
            "file4=@/abs/c.png",
            "http://127.0.0.1:8080/upload",
        ]
    );
}
