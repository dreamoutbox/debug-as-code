use std::env;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;

const DEFAULT_PORT: u16 = 18080;

fn parse_port() -> u16 {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--port"
            && let Some(raw) = args.next()
        {
            return raw.parse::<u16>().expect("--port must be a valid u16");
        }
        if let Some(raw) = arg.strip_prefix("--port=") {
            return raw.parse::<u16>().expect("--port must be a valid u16");
        }
    }
    DEFAULT_PORT
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

fn header_value<'a>(head: &'a str, target: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (key, val) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(target).then(|| val.trim())
    })
}

fn write_response(stream: &mut TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn handle_connection(mut stream: TcpStream) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find_header_end(&buf) {
                    break pos;
                }
            }
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let request_line = head.lines().next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default();

    let content_length = header_value(&head, "content-length")
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(0);

    if header_value(&head, "expect").is_some_and(|val| val.eq_ignore_ascii_case("100-continue")) {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }

    if method == "GET" && path == "/health" {
        write_response(&mut stream, "ok");
        return;
    }

    let body_end = (body_start + content_length).min(buf.len());
    let body = String::from_utf8_lossy(&buf[body_start..body_end]);
    let x_demo = header_value(&head, "x-demo").unwrap_or("");
    let content_type = header_value(&head, "content-type").unwrap_or("");
    let reply =
        format!("method={method}\npath={path}\nx-demo={x_demo}\ncontent-type={content_type}\n{body}");
    write_response(&mut stream, &reply);
}

fn main() {
    let port = parse_port();
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("failed to bind TCP listener");
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        handle_connection(stream);
    }
}
