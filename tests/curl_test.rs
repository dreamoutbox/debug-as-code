use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::thread;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use serde_json::Value;

const TEST_SECRET: &str = "curl-phase5-secret-token";

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_nanos();
    let dir = env::temp_dir().join(format!("dbac_curl_{label}_{}_{nanos}", process::id()));
    fs::create_dir_all(&dir).expect("failed to create temp directory");
    dir
}

fn spawn_echo_server(expected_requests: usize) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("failed to bind echo server");
    let addr = listener.local_addr().expect("listener addr");
    let base_url = format!("http://127.0.0.1:{}", addr.port());
    let handle = thread::spawn(move || {
        for _ in 0..expected_requests {
            let Ok((stream, _)) = listener.accept() else {
                break;
            };
            handle_connection(stream);
        }
    });
    (base_url, handle)
}

fn handle_connection(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find_subslice(&buffer, b"\r\n\r\n") {
                    break pos;
                }
            }
            Err(_) => return,
        }
    };

    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default().to_owned();
    let mut headers = BTreeMap::new();
    let mut content_length: usize = 0;

    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            let lower = key.trim().to_ascii_lowercase();
            let val = value.trim().to_owned();
            if lower == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0);
            }
            headers.insert(lower, val);
        }
    }

    let body_start = header_end + 4;
    while buffer.len() < body_start + content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    let body_end = (body_start + content_length).min(buffer.len());
    let body = String::from_utf8_lossy(&buffer[body_start..body_end]).into_owned();

    let payload = serde_json::json!({
        "request_line": request_line,
        "headers": headers,
        "body": body,
    })
    .to_string();

    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[test]
fn structured_curl_sends_json_text_headers_auth_and_files() {
    let dir = temp_dir("all_modes");
    let file_a = dir.join("a.txt");
    let file_b = dir.join("b.txt");
    fs::write(&file_a, "alpha-payload").expect("write a.txt");
    fs::write(&file_b, "beta-payload").expect("write b.txt");

    let (base_url, server) = spawn_echo_server(5);
    let script_path = dir.join("curl_modes.dbac");
    let script = format!(
        r#"
PASS = secret_env("API_PASSWORD")

r1 = curl(
    url = "{base_url}/json",
    method = "POST",
    headers = {{"X-Custom": "hello"}},
    body_json = {{"key": "value", "count": 2}},
    auth = "admin:" + PASS,
).wait()
expect(r1.status == 200, "r1 status")
print("R1=" + r1.body)

r2 = curl(
    url = "{base_url}/json-override",
    method = "PUT",
    headers = {{"Content-Type": "application/vnd.test+json"}},
    body_json = {{"ok": True}},
).wait()
expect(r2.status == 200, "r2 status")
print("R2=" + r2.body)

r3 = curl(
    url = "{base_url}/text",
    method = "POST",
    body_text = "@literal-text",
).wait()
expect(r3.status == 200, "r3 status")
print("R3=" + r3.body)

r4 = curl(
    url = "{base_url}/upload",
    method = "POST",
    files = ["a.txt", "doc=@b.txt"],
).wait()
expect(r4.status == 200, "r4 status")
print("R4=" + r4.body)

r5 = curl(url = "{base_url}/get").wait()
expect(r5.status == 200, "r5 status")
print("R5=" + r5.body)
"#
    );
    fs::write(&script_path, script).expect("write curl_modes.dbac");

    let output = dbac_cmd()
        .arg(&script_path)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .env("API_PASSWORD", TEST_SECRET)
        .output()
        .expect("execute dbac curl_modes.dbac");

    let _ = server.join();
    let _ = fs::remove_dir_all(&dir); // Best-effort cleanup of temporary test directory.

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "curl_modes.dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        !stdout.contains(TEST_SECRET) && !stderr.contains(TEST_SECRET),
        "secret leaked in curl output:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );

    let r1 = extract_echo(&stdout, "R1=");
    assert_eq!(r1["request_line"], "POST /json HTTP/1.1");
    assert_eq!(r1["headers"]["x-custom"], "hello");
    assert_eq!(r1["headers"]["content-type"], "application/json");
    assert!(
        r1["headers"]["authorization"]
            .as_str()
            .is_some_and(|val| val.starts_with("Basic ")),
        "expected Basic auth header: {r1}"
    );
    let r1_body: Value =
        serde_json::from_str(r1["body"].as_str().expect("r1 body")).expect("valid json body");
    assert_eq!(r1_body, serde_json::json!({"key": "value", "count": 2}));

    let r2 = extract_echo(&stdout, "R2=");
    assert_eq!(r2["request_line"], "PUT /json-override HTTP/1.1");
    assert_eq!(r2["headers"]["content-type"], "application/vnd.test+json");

    let r3 = extract_echo(&stdout, "R3=");
    assert_eq!(r3["request_line"], "POST /text HTTP/1.1");
    assert_eq!(r3["body"], "@literal-text");

    let r4 = extract_echo(&stdout, "R4=");
    assert_eq!(r4["request_line"], "POST /upload HTTP/1.1");
    assert!(
        r4["headers"]["content-type"]
            .as_str()
            .is_some_and(|val| val.starts_with("multipart/form-data;")),
        "expected multipart content-type: {r4}"
    );
    let r4_body = r4["body"].as_str().expect("r4 body");
    assert!(
        r4_body.contains("name=\"file1\"")
            && r4_body.contains("alpha-payload")
            && r4_body.contains("name=\"doc\"")
            && r4_body.contains("beta-payload"),
        "expected both uploaded files in multipart body:\n{r4_body}"
    );

    let r5 = extract_echo(&stdout, "R5=");
    assert_eq!(r5["request_line"], "GET /get HTTP/1.1");
}

#[test]
fn structured_curl_rejects_mutually_exclusive_body_and_legacy_list() {
    let dir = temp_dir("errors");
    let cases = [
        r#"curl(url = "http://127.0.0.1:1/x", body_json = {"a": 1}, body_text = "hi")"#,
        r#"curl(["http://127.0.0.1:1/x"])"#,
    ];
    for (idx, body) in cases.iter().enumerate() {
        let script_path = dir.join(format!("err_{idx}.dbac"));
        fs::write(&script_path, body).expect("write err script");
        let output = dbac_cmd()
            .arg(&script_path)
            .output()
            .expect("execute dbac on invalid curl script");
        assert_eq!(
            output.status.code(),
            Some(1),
            "expected exit code 1 for '{body}', got {:?}, stderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let _ = fs::remove_dir_all(&dir); // Best-effort cleanup of temporary test directory.
}

fn extract_echo(stdout: &str, prefix: &str) -> Value {
    let line = stdout
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("missing line prefixed with '{prefix}' in stdout:\n{stdout}"));
    serde_json::from_str(line)
        .unwrap_or_else(|err| panic!("invalid JSON echo payload '{line}': {err}"))
}
