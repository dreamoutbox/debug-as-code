use std::io;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use serde_json::json;

use crate::backend::StopOutcome;
use crate::backend::termination;
use crate::dap::DapClient;
use crate::dap::DapOptions;
use crate::dap::read_message;
use crate::dap::write_message;

pub(super) struct ChannelReader {
    rx: Receiver<Vec<u8>>,
    buffer: Vec<u8>,
    pos: usize,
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

pub(super) struct ChannelWriter {
    tx: Sender<Vec<u8>>,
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

pub(super) fn spawn_fake_client<F>(handler: F) -> (DapClient, thread::JoinHandle<()>)
where
    F: FnOnce(&mut BufReader<ChannelReader>, &mut ChannelWriter) + Send + 'static,
{
    let (to_adapter_tx, to_adapter_rx) = mpsc::channel();
    let (to_client_tx, to_client_rx) = mpsc::channel();
    let options = DapOptions {
        request_timeout: Duration::from_millis(500),
        ..DapOptions::default()
    };
    let client = DapClient::from_stdio(
        ChannelReader {
            rx: to_client_rx,
            buffer: Vec::new(),
            pos: 0,
        },
        ChannelWriter { tx: to_adapter_tx },
        options,
    );
    let handle = thread::spawn(move || {
        let mut reader = BufReader::new(ChannelReader {
            rx: to_adapter_rx,
            buffer: Vec::new(),
            pos: 0,
        });
        let mut writer = ChannelWriter { tx: to_client_tx };
        handler(&mut reader, &mut writer);
    });
    (client, handle)
}

pub(super) fn send_json(writer: &mut ChannelWriter, value: &Value) {
    let encoded = serde_json::to_string(value).expect("serialize JSON");
    write_message(writer, &encoded).expect("write message");
}

pub(super) fn recv_json(reader: &mut BufReader<ChannelReader>) -> Option<Value> {
    let raw = read_message(reader).expect("read message")?;
    Some(serde_json::from_str(&raw).expect("parse JSON"))
}

#[test]
fn graceful_stop_returns_graceful_when_exited_event_arrives() {
    let (mut client, handle) = spawn_fake_client(|reader, writer| {
        send_json(
            writer,
            &json!({ "seq": 1, "type": "event", "event": "exited", "body": { "exitCode": 0 } }),
        );
        if let Some(req) = recv_json(reader) {
            let seq = req["seq"].as_i64().unwrap_or(0);
            send_json(
                writer,
                &json!({
                    "seq": 2,
                    "type": "response",
                    "request_seq": seq,
                    "success": true,
                    "command": req["command"],
                }),
            );
        }
    });

    let interrupted = AtomicBool::new(false);
    let outcome = termination::finish_graceful_or_escalate(
        &mut client,
        Duration::from_millis(300),
        &interrupted,
    )
    .expect("graceful finish should succeed");
    assert_eq!(outcome, StopOutcome::Graceful);
    drop(client);
    handle.join().expect("adapter thread");
}

#[test]
fn graceful_stop_escalates_on_timeout_and_interrupt() {
    let (mut timeout_client, timeout_handle) = spawn_fake_client(|reader, writer| {
        if let Some(req) = recv_json(reader) {
            let seq = req["seq"].as_i64().unwrap_or(0);
            send_json(
                writer,
                &json!({
                    "seq": 1,
                    "type": "response",
                    "request_seq": seq,
                    "success": true,
                    "command": req["command"],
                }),
            );
        }
    });

    let interrupted = AtomicBool::new(false);
    let outcome = termination::finish_graceful_or_escalate(
        &mut timeout_client,
        Duration::from_millis(60),
        &interrupted,
    )
    .expect("timeout escalation should succeed");
    assert_eq!(outcome, StopOutcome::ForceKilledAfterTimeout);
    drop(timeout_client);
    timeout_handle.join().expect("timeout adapter thread");

    let (mut interrupt_client, interrupt_handle) = spawn_fake_client(|reader, writer| {
        if let Some(req) = recv_json(reader) {
            let seq = req["seq"].as_i64().unwrap_or(0);
            send_json(
                writer,
                &json!({
                    "seq": 1,
                    "type": "response",
                    "request_seq": seq,
                    "success": true,
                    "command": req["command"],
                }),
            );
        }
    });

    let interrupt_flag = AtomicBool::new(true);
    let outcome = termination::finish_graceful_or_escalate(
        &mut interrupt_client,
        Duration::from_secs(5),
        &interrupt_flag,
    )
    .expect("interrupt escalation should succeed");
    assert_eq!(outcome, StopOutcome::ForceKilledAfterTimeout);
    drop(interrupt_client);
    interrupt_handle.join().expect("interrupt adapter thread");
}

#[test]
fn force_kill_session_disconnects_and_returns_force_killed() {
    let (mut client, handle) = spawn_fake_client(|reader, writer| {
        let req = recv_json(reader).expect("disconnect request");
        assert_eq!(req["command"], json!("disconnect"));
        let seq = req["seq"].as_i64().unwrap_or(0);
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": seq,
                "success": true,
                "command": "disconnect",
            }),
        );
    });

    let outcome = termination::force_kill_session(&mut client);
    assert_eq!(outcome, StopOutcome::ForceKilled);
    drop(client);
    handle.join().expect("adapter thread");
}
