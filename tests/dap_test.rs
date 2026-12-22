use dbac::dap::DapClient;
use dbac::dap::DapError;
use dbac::dap::DapOptions;
use dbac::dap::read_message;
use dbac::dap::write_message;
use serde_json::Value;
use serde_json::json;
use std::io;
use std::io::BufReader;
use std::io::Cursor;
use std::io::Read;
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

struct ChannelReader {
    rx: Receiver<Vec<u8>>,
    buffer: Vec<u8>,
    pos: usize,
}

impl ChannelReader {
    fn new(rx: Receiver<Vec<u8>>) -> Self {
        Self {
            rx,
            buffer: Vec::new(),
            pos: 0,
        }
    }
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.pos >= self.buffer.len() {
            match self.rx.recv() {
                Ok(chunk) => {
                    self.buffer = chunk;
                    self.pos = 0;
                }
                Err(_) => return Ok(0),
            }
        }

        let available = &self.buffer[self.pos..];
        let count = available.len().min(out.len());
        out[..count].copy_from_slice(&available[..count]);
        self.pos += count;
        Ok(count)
    }
}

struct ChannelWriter {
    tx: Sender<Vec<u8>>,
}

impl ChannelWriter {
    fn new(tx: Sender<Vec<u8>>) -> Self {
        Self { tx }
    }
}

impl Write for ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.tx
            .send(buf.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "channel closed"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct FakeAdapterHandle {
    client: DapClient,
    join: Option<JoinHandle<Vec<Value>>>,
}

impl FakeAdapterHandle {
    fn finish(mut self) -> Vec<Value> {
        let handle = self.join.take().expect("adapter thread already joined");
        drop(self.client);
        handle.join().expect("fake adapter thread panicked")
    }
}

fn spawn_fake_adapter<F>(options: DapOptions, handler: F) -> FakeAdapterHandle
where
    F: FnOnce(&mut BufReader<ChannelReader>, &mut ChannelWriter) -> Vec<Value> + Send + 'static,
{
    let (client_to_adapter_tx, client_to_adapter_rx) = mpsc::channel();
    let (adapter_to_client_tx, adapter_to_client_rx) = mpsc::channel();

    let client = DapClient::from_stdio(
        ChannelReader::new(adapter_to_client_rx),
        ChannelWriter::new(client_to_adapter_tx),
        options,
    );

    let join = thread::spawn(move || {
        let mut reader = BufReader::new(ChannelReader::new(client_to_adapter_rx));
        let mut writer = ChannelWriter::new(adapter_to_client_tx);
        handler(&mut reader, &mut writer)
    });

    FakeAdapterHandle {
        client,
        join: Some(join),
    }
}

fn send_json(writer: &mut ChannelWriter, value: &Value) {
    let encoded = serde_json::to_string(value).expect("serialize fake adapter JSON");
    write_message(writer, &encoded).expect("write framed fake adapter message");
}

fn recv_json(reader: &mut BufReader<ChannelReader>) -> Option<Value> {
    let raw = read_message(reader).expect("read framed message from client")?;
    Some(serde_json::from_str(&raw).expect("parse client JSON"))
}

#[test]
fn framing_round_trip_and_header_variants() {
    let mut wire = Vec::new();
    let first =
        json!({"seq": 1, "type": "event", "event": "output", "body": {"output": "hi"}}).to_string();
    let second = json!({"seq": 2, "type": "event", "event": "output", "body": {"output": "café"}})
        .to_string();

    write_message(&mut wire, &first).expect("write first message");
    let header_block = format!(
        "Content-Type: application/vscode-jsonrpc; charset=utf-8\ncontent-length: {}\n\n{second}",
        second.len()
    );
    wire.extend_from_slice(header_block.as_bytes());

    let mut reader = BufReader::new(Cursor::new(wire));
    assert_eq!(
        read_message(&mut reader).expect("read first"),
        Some(first),
        "first framed message should round-trip identically"
    );
    assert_eq!(
        read_message(&mut reader).expect("read second"),
        Some(second),
        "lowercase content-length with extra header and LF endings should parse"
    );
    assert_eq!(
        read_message(&mut reader).expect("read eof"),
        None,
        "clean EOF after last message should return Ok(None)"
    );
}

#[test]
fn framing_rejects_malformed_headers_and_truncation() {
    let cases: [(&[u8], &str); 4] = [
        (
            b"Content-Type: application/json\r\n\r\n{}",
            "missing Content-Length",
        ),
        (
            b"Content-Length: nope\r\n\r\n{}",
            "non-numeric Content-Length",
        ),
        (b"NotAHeaderLine\r\n\r\n{}", "header without colon"),
        (b"Content-Length: 20\r\n\r\n{\"a\":1}", "truncated body"),
    ];

    for (input, label) in cases {
        let mut reader = BufReader::new(Cursor::new(input));
        let err = read_message(&mut reader).expect_err(&format!("{label} must error"));
        match (label, err) {
            ("truncated body", DapError::Disconnected) => {}
            ("truncated body", other) => panic!("expected Disconnected for {label}, got {other:?}"),
            (_, DapError::Framing(_)) => {}
            (_, other) => panic!("expected Framing error for {label}, got {other:?}"),
        }
    }
}

#[test]
fn initialize_with_early_initialized_event_before_launch() {
    let fake = spawn_fake_adapter(DapOptions::default(), |reader, writer| {
        let mut seen = Vec::new();
        while let Some(msg) = recv_json(reader) {
            let seq = msg["seq"].as_i64().unwrap_or(0);
            let cmd = msg["command"].as_str().unwrap_or("").to_string();
            seen.push(msg);

            match cmd.as_str() {
                "initialize" => {
                    send_json(
                        writer,
                        &json!({
                            "seq": 1,
                            "type": "response",
                            "request_seq": seq,
                            "success": true,
                            "command": "initialize",
                            "body": { "supportsConfigurationDoneRequest": true }
                        }),
                    );
                    // Mirrors gdb -i dap: emits initialized right after initialize, before launch.
                    send_json(
                        writer,
                        &json!({
                            "seq": 2,
                            "type": "event",
                            "event": "initialized"
                        }),
                    );
                }
                "launch" => {
                    send_json(
                        writer,
                        &json!({
                            "seq": 3,
                            "type": "response",
                            "request_seq": seq,
                            "success": true,
                            "command": "launch"
                        }),
                    );
                    break;
                }
                _ => {}
            }
        }
        seen
    });

    let mut fake = fake;
    let caps = fake
        .client
        .initialize("gdb")
        .expect("initialize should succeed");
    assert_eq!(caps["supportsConfigurationDoneRequest"], json!(true));

    fake.client
        .wait_for_initialized(Duration::from_secs(2))
        .expect("wait_for_initialized should succeed before launch");

    fake.client
        .launch(json!({ "program": "app", "stopAtBeginningOfMainSubprogram": true }))
        .expect("launch should succeed");

    let recorded = fake.finish();
    assert_eq!(recorded.len(), 2, "expected initialize and launch requests");
    assert_eq!(recorded[0]["arguments"]["adapterID"], json!("gdb"));
    assert_eq!(
        recorded[0]["arguments"]["supportsVariableType"],
        json!(true)
    );
}

#[test]
fn interleaved_events_reverse_request_and_response_correlation() {
    let fake = spawn_fake_adapter(DapOptions::default(), |reader, writer| {
        let mut seen = Vec::new();
        let req = recv_json(reader).expect("threads request");
        let threads_seq = req["seq"].as_i64().expect("seq");
        seen.push(req);

        // Emit an unrelated response, output event, reverse request, and stopped event
        // before replying to the active threads request.
        send_json(
            writer,
            &json!({
                "seq": 10,
                "type": "response",
                "request_seq": 999,
                "success": true,
                "command": "stale"
            }),
        );
        send_json(
            writer,
            &json!({
                "seq": 11,
                "type": "event",
                "event": "output",
                "body": { "category": "stdout", "output": "booting...\n" }
            }),
        );
        send_json(
            writer,
            &json!({
                "seq": 12,
                "type": "request",
                "command": "runInTerminal",
                "arguments": { "args": ["app"] }
            }),
        );
        let reverse_reply = recv_json(reader).expect("reverse request reply");
        seen.push(reverse_reply);

        send_json(
            writer,
            &json!({
                "seq": 13,
                "type": "event",
                "event": "stopped",
                "body": {
                    "reason": "breakpoint",
                    "threadId": 7,
                    "allThreadsStopped": true,
                    "description": "hit bp"
                }
            }),
        );
        send_json(
            writer,
            &json!({
                "seq": 14,
                "type": "response",
                "request_seq": threads_seq,
                "success": true,
                "command": "threads",
                "body": { "threads": [{ "id": 7, "name": "main" }] }
            }),
        );
        seen
    });

    let mut fake = fake;
    let threads = fake.client.threads().expect("threads should correlate");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, 7);
    assert_eq!(threads[0].name, "main");

    let stopped = fake
        .client
        .wait_for_stopped(Duration::from_secs(2))
        .expect("wait_for_stopped should skip output event");
    assert_eq!(stopped.reason, "breakpoint");
    assert_eq!(stopped.thread_id, Some(7));
    assert_eq!(stopped.all_threads_stopped, Some(true));
    assert_eq!(stopped.description.as_deref(), Some("hit bp"));

    let outputs = fake.client.drain_outputs();
    assert_eq!(outputs.len(), 1, "output event must be preserved");
    assert_eq!(outputs[0].category.as_deref(), Some("stdout"));
    assert_eq!(outputs[0].output, "booting...\n");

    let recorded = fake.finish();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[1]["type"], json!("response"));
    assert_eq!(recorded[1]["request_seq"], json!(12));
    assert_eq!(recorded[1]["success"], json!(false));
    assert_eq!(recorded[1]["command"], json!("runInTerminal"));
}

#[test]
fn wait_for_stopped_reports_timeout_and_unexpected_exit() {
    let mut timeout_fake = spawn_fake_adapter(DapOptions::default(), |_reader, writer| {
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "event",
                "event": "output",
                "body": { "output": "still running" }
            }),
        );
        thread::sleep(Duration::from_millis(120));
        Vec::new()
    });

    let err = timeout_fake
        .client
        .wait_for_stopped(Duration::from_millis(40))
        .expect_err("should time out without stopped event");
    assert!(
        matches!(err, DapError::Timeout { .. }),
        "expected Timeout error, got {err:?}"
    );
    timeout_fake.finish();

    let mut terminated_fake = spawn_fake_adapter(DapOptions::default(), |_reader, writer| {
        send_json(
            writer,
            &json!({ "seq": 1, "type": "event", "event": "terminated" }),
        );
        Vec::new()
    });
    let err = terminated_fake
        .client
        .wait_for_stopped(Duration::from_secs(2))
        .expect_err("terminated before stopped must error");
    assert!(
        matches!(err, DapError::UnexpectedExit { .. }),
        "expected UnexpectedExit for terminated, got {err:?}"
    );
    terminated_fake.finish();

    let mut exited_fake = spawn_fake_adapter(DapOptions::default(), |_reader, writer| {
        send_json(
            writer,
            &json!({ "seq": 1, "type": "event", "event": "exited", "body": { "exitCode": 42 } }),
        );
        Vec::new()
    });
    let err = exited_fake
        .client
        .wait_for_stopped(Duration::from_secs(2))
        .expect_err("exited before stopped must error");
    match err {
        DapError::UnexpectedExit { reason } => {
            assert!(
                reason.contains("42"),
                "expected exit code 42 in reason, got {reason:?}"
            );
        }
        other => panic!("expected UnexpectedExit for exited, got {other:?}"),
    }
    exited_fake.finish();
}

#[test]
fn adapter_error_response_returns_command_and_message() {
    let mut fake = spawn_fake_adapter(DapOptions::default(), |reader, writer| {
        let req = recv_json(reader).expect("evaluate request");
        let seq = req["seq"].as_i64().expect("seq");
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": seq,
                "success": false,
                "command": "evaluate",
                "message": "No symbol 'missing' in current context"
            }),
        );
        vec![req]
    });

    let err = fake
        .client
        .evaluate("missing", Some(1), "watch")
        .expect_err("error response must return Err");
    match err {
        DapError::AdapterError { command, message } => {
            assert_eq!(command, "evaluate");
            assert_eq!(message, "No symbol 'missing' in current context");
        }
        other => panic!("expected AdapterError, got {other:?}"),
    }
    fake.finish();
}

#[test]
fn verbose_traffic_always_runs_redactor() {
    let secret = "super-secret-token-98765";
    let captured = Arc::new(Mutex::new(Vec::<String>::new()));
    let captured_for_sink = Arc::clone(&captured);

    let options = DapOptions {
        request_timeout: Duration::from_secs(2),
        verbose: true,
        redactor: Some(Arc::new(move |text| text.replace(secret, "****"))),
        traffic_sink: Some(Arc::new(move |line| {
            captured_for_sink
                .lock()
                .expect("captured lock")
                .push(line.to_string());
        })),
    };

    let mut fake = spawn_fake_adapter(options, move |reader, writer| {
        let req = recv_json(reader).expect("launch request");
        let seq = req["seq"].as_i64().expect("seq");
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": seq,
                "success": true,
                "command": "launch",
                "body": { "echo": secret }
            }),
        );
        vec![req]
    });

    fake.client
        .launch(json!({ "program": "app", "env": { "TOKEN": secret } }))
        .expect("launch should succeed");
    fake.finish();

    let lines = captured.lock().expect("captured lock");
    assert_eq!(
        lines.len(),
        2,
        "expected outbound and inbound verbose traffic lines, got {lines:?}"
    );
    for line in lines.iter() {
        assert!(
            !line.contains(secret),
            "secret leaked into verbose DAP traffic line: {line}"
        );
        assert!(
            line.contains("****"),
            "expected redacted placeholder in traffic line: {line}"
        );
    }
}

#[test]
fn typed_requests_serialize_expected_payloads_and_parse_responses() {
    let mut fake = spawn_fake_adapter(DapOptions::default(), |reader, writer| {
        let mut seen = Vec::new();
        while let Some(msg) = recv_json(reader) {
            let seq = msg["seq"].as_i64().expect("seq");
            let cmd = msg["command"].as_str().expect("command").to_string();
            seen.push(msg);

            let body = match cmd.as_str() {
                "setBreakpoints" => json!({
                    "breakpoints": [{ "id": 1, "verified": true, "line": 22 }]
                }),
                "setFunctionBreakpoints" => json!({
                    "breakpoints": [{ "id": 2, "verified": false, "message": "pending" }]
                }),
                "threads" => json!({
                    "threads": [{ "id": 1, "name": "main" }]
                }),
                "stackTrace" => json!({
                    "stackFrames": [{
                        "id": 10,
                        "name": "verify_user",
                        "source": { "name": "main.rs", "path": "src/main.rs" },
                        "line": 27,
                        "column": 5
                    }]
                }),
                "scopes" => json!({
                    "scopes": [{
                        "name": "Locals",
                        "variablesReference": 3,
                        "expensive": false
                    }]
                }),
                "variables" => json!({
                    "variables": [{
                        "name": "score",
                        "value": "35",
                        "type": "i32",
                        "variablesReference": 0
                    }]
                }),
                "evaluate" => json!({
                    "result": "35",
                    "type": "i32",
                    "variablesReference": 0
                }),
                "configurationDone" | "next" | "stepIn" | "stepOut" | "continue" | "disconnect" => {
                    Value::Null
                }
                other => panic!("unexpected command: {other}"),
            };

            let mut reply = json!({
                "seq": seq + 100,
                "type": "response",
                "request_seq": seq,
                "success": true,
                "command": cmd,
            });
            if !body.is_null() {
                reply["body"] = body;
            }
            send_json(writer, &reply);

            if cmd == "disconnect" {
                break;
            }
        }
        seen
    });

    let line_bps = fake
        .client
        .set_breakpoints("src/main.rs", &[22])
        .expect("set_breakpoints");
    assert_eq!(line_bps.len(), 1);
    assert_eq!(line_bps[0].id, Some(1));
    assert!(line_bps[0].verified);
    assert_eq!(line_bps[0].line, Some(22));

    let fn_bps = fake
        .client
        .set_function_breakpoints(&["simple::verify_user".to_string()])
        .expect("set_function_breakpoints");
    assert_eq!(fn_bps.len(), 1);
    assert!(!fn_bps[0].verified);
    assert_eq!(fn_bps[0].message.as_deref(), Some("pending"));

    fake.client
        .configuration_done()
        .expect("configuration_done");

    let threads = fake.client.threads().expect("threads");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, 1);

    let frames = fake
        .client
        .stack_trace(1, Some(0), Some(10))
        .expect("stack_trace");
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].id, 10);
    assert_eq!(frames[0].name, "verify_user");
    assert_eq!(frames[0].line, 27);
    assert_eq!(frames[0].column, 5);
    assert_eq!(
        frames[0].source.as_ref().and_then(|s| s.path.as_deref()),
        Some("src/main.rs")
    );

    let scopes = fake.client.scopes(10).expect("scopes");
    assert_eq!(scopes.len(), 1);
    assert_eq!(scopes[0].name, "Locals");
    assert_eq!(scopes[0].variables_reference, 3);
    assert!(!scopes[0].expensive);

    let vars = fake.client.variables(3).expect("variables");
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0].name, "score");
    assert_eq!(vars[0].value, "35");
    assert_eq!(vars[0].var_type.as_deref(), Some("i32"));
    assert_eq!(vars[0].variables_reference, 0);

    let eval = fake
        .client
        .evaluate("score", Some(10), "watch")
        .expect("evaluate");
    assert_eq!(eval.result, "35");
    assert_eq!(eval.var_type.as_deref(), Some("i32"));
    assert_eq!(eval.variables_reference, 0);

    fake.client.next(1).expect("next");
    fake.client.step_in(1).expect("step_in");
    fake.client.step_out(1).expect("step_out");
    fake.client.continue_exec(1).expect("continue_exec");
    fake.client.disconnect(true).expect("disconnect");

    let recorded = fake.finish();
    let commands: Vec<&str> = recorded
        .iter()
        .map(|msg| msg["command"].as_str().expect("command"))
        .collect();
    assert_eq!(
        commands,
        vec![
            "setBreakpoints",
            "setFunctionBreakpoints",
            "configurationDone",
            "threads",
            "stackTrace",
            "scopes",
            "variables",
            "evaluate",
            "next",
            "stepIn",
            "stepOut",
            "continue",
            "disconnect",
        ]
    );
    assert_eq!(
        recorded[0]["arguments"],
        json!({ "source": { "path": "src/main.rs" }, "breakpoints": [{ "line": 22 }] })
    );
    assert_eq!(
        recorded[1]["arguments"],
        json!({ "breakpoints": [{ "name": "simple::verify_user" }] })
    );
    assert_eq!(
        recorded[4]["arguments"],
        json!({ "threadId": 1, "startFrame": 0, "levels": 10 })
    );
    assert_eq!(recorded[7]["arguments"]["frameId"], json!(10));
    assert_eq!(recorded[7]["arguments"]["context"], json!("watch"));
    assert_eq!(
        recorded[12]["arguments"],
        json!({ "terminateDebuggee": true })
    );
}

#[test]
fn unexpected_stdout_close_wakes_waiters_without_deadlock() {
    let mut request_fake = spawn_fake_adapter(
        DapOptions {
            request_timeout: Duration::from_secs(5),
            ..DapOptions::default()
        },
        |reader, _writer| {
            // Read one request and immediately close stdout without replying.
            let _ = recv_json(reader);
            Vec::new()
        },
    );

    let err = request_fake
        .client
        .threads()
        .expect_err("closing adapter stdout must fail pending request");
    assert!(
        matches!(err, DapError::Disconnected),
        "expected Disconnected for closed stdout during request, got {err:?}"
    );
    request_fake.finish();

    let mut event_fake = spawn_fake_adapter(
        DapOptions {
            request_timeout: Duration::from_secs(5),
            ..DapOptions::default()
        },
        |_reader, _writer| {
            thread::sleep(Duration::from_millis(20));
            Vec::new()
        },
    );

    let err = event_fake
        .client
        .wait_for_stopped(Duration::from_secs(5))
        .expect_err("closing adapter stdout must wake wait_for_stopped");
    assert!(
        matches!(err, DapError::Disconnected),
        "expected Disconnected for closed stdout during event wait, got {err:?}"
    );
    event_fake.finish();
}

#[test]
fn drain_events_returns_buffered_non_output_events_in_order() {
    let mut fake = spawn_fake_adapter(DapOptions::default(), |_reader, writer| {
        send_json(
            writer,
            &json!({ "seq": 1, "type": "event", "event": "process", "body": { "name": "app" } }),
        );
        send_json(
            writer,
            &json!({ "seq": 2, "type": "event", "event": "output", "body": { "output": "log" } }),
        );
        send_json(
            writer,
            &json!({ "seq": 3, "type": "event", "event": "continued", "body": { "threadId": 1 } }),
        );
        Vec::new()
    });

    // Wait for the last event to arrive so ordering checks are deterministic.
    let continued = fake
        .client
        .wait_for_event("continued", Duration::from_secs(2))
        .expect("continued event");
    assert_eq!(continued.seq, 3);

    let outputs = fake.client.drain_outputs();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].output, "log");

    let remaining = fake.client.drain_events();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].event, "process");
    fake.finish();
}

#[test]
fn spawn_nonexistent_adapter_returns_io_error() {
    let result = DapClient::spawn(
        "definitely-no-such-dap-adapter-bin",
        &[],
        &[],
        DapOptions::default(),
    );
    assert!(
        matches!(result, Err(DapError::Io(_))),
        "spawning nonexistent adapter should return DapError::Io"
    );
}

#[test]
fn process_event_captures_pid_while_preserving_event() {
    let mut fake = spawn_fake_adapter(DapOptions::default(), |_reader, writer| {
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "event",
                "event": "process",
                "body": {
                    "name": "/app",
                    "systemProcessId": 4242,
                    "isLocalProcess": true,
                    "startMethod": "launch"
                }
            }),
        );
        send_json(
            writer,
            &json!({ "seq": 2, "type": "event", "event": "initialized" }),
        );
        Vec::new()
    });

    fake.client
        .wait_for_initialized(Duration::from_secs(2))
        .expect("initialized event");
    assert_eq!(fake.client.debuggee_pid(), Some(4242));

    let events = fake.client.drain_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event, "process");
    fake.finish();
}

#[test]
fn initialize_captures_supports_terminate_request() {
    let mut supported_fake = spawn_fake_adapter(DapOptions::default(), |reader, writer| {
        let req = recv_json(reader).expect("initialize request");
        let seq = req["seq"].as_i64().expect("seq");
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": seq,
                "success": true,
                "command": "initialize",
                "body": { "supportsTerminateRequest": true }
            }),
        );
        vec![req]
    });

    assert!(!supported_fake.client.supports_terminate_request());
    supported_fake
        .client
        .initialize("gdb")
        .expect("initialize should succeed");
    assert!(supported_fake.client.supports_terminate_request());
    supported_fake.finish();

    let mut unsupported_fake = spawn_fake_adapter(DapOptions::default(), |reader, writer| {
        let req = recv_json(reader).expect("initialize request");
        let seq = req["seq"].as_i64().expect("seq");
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": seq,
                "success": true,
                "command": "initialize",
                "body": { "supportTerminateDebuggee": true }
            }),
        );
        vec![req]
    });

    unsupported_fake
        .client
        .initialize("lldb")
        .expect("initialize should succeed");
    assert!(!unsupported_fake.client.supports_terminate_request());
    unsupported_fake.finish();
}

#[test]
fn terminate_request_serializes_and_handles_success() {
    let mut fake = spawn_fake_adapter(DapOptions::default(), |reader, writer| {
        let req = recv_json(reader).expect("terminate request");
        let seq = req["seq"].as_i64().expect("seq");
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": seq,
                "success": true,
                "command": "terminate"
            }),
        );
        vec![req]
    });

    fake.client.terminate().expect("terminate should succeed");
    let recorded = fake.finish();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0]["command"], json!("terminate"));
}

#[test]
fn wait_for_exit_handles_exited_terminated_and_timeout() {
    let mut exited_fake = spawn_fake_adapter(DapOptions::default(), |_reader, writer| {
        send_json(
            writer,
            &json!({ "seq": 1, "type": "event", "event": "exited", "body": { "exitCode": 0 } }),
        );
        Vec::new()
    });
    exited_fake
        .client
        .wait_for_exit(Duration::from_secs(2))
        .expect("wait_for_exit should succeed on exited");
    assert!(exited_fake.client.has_exited());
    exited_fake
        .client
        .wait_for_exit(Duration::from_millis(10))
        .expect("subsequent wait_for_exit should return immediately");
    exited_fake.finish();

    let mut terminated_fake = spawn_fake_adapter(DapOptions::default(), |_reader, writer| {
        send_json(
            writer,
            &json!({ "seq": 1, "type": "event", "event": "terminated" }),
        );
        Vec::new()
    });
    terminated_fake
        .client
        .wait_for_exit(Duration::from_secs(2))
        .expect("wait_for_exit should succeed on terminated");
    assert!(terminated_fake.client.has_exited());
    terminated_fake.finish();

    let mut timeout_fake = spawn_fake_adapter(DapOptions::default(), |_reader, _writer| {
        thread::sleep(Duration::from_millis(120));
        Vec::new()
    });
    assert!(!timeout_fake.client.has_exited());
    let err = timeout_fake
        .client
        .wait_for_exit(Duration::from_millis(40))
        .expect_err("wait_for_exit should time out without exit event");
    assert!(
        matches!(err, DapError::Timeout { .. }),
        "expected Timeout error, got {err:?}"
    );
    timeout_fake.finish();
}
