use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde_json::json;

use crate::backend::BackendAdapter;
use crate::backend::GdbAdapter;
use crate::backend::ResolvedTarget;
use crate::backend::adapter_for;
use crate::backend::gdb_adapter;
use crate::backend::termination_test::recv_json;
use crate::backend::termination_test::send_json;
use crate::backend::termination_test::spawn_fake_client;
use crate::script::BackendKind;

#[test]
fn launch_args_formats_env_as_object_and_stops_at_main() {
    let adapter = GdbAdapter::with_rust_paths(None, None, None);
    let target = ResolvedTarget {
        program: PathBuf::from("target/debug/simple"),
        args: vec!["--port".to_owned(), "8080".to_owned()],
        env: BTreeMap::from([
            ("ALPHA".to_owned(), "1".to_owned()),
            ("BETA".to_owned(), "two".to_owned()),
        ]),
        cwd: PathBuf::from("work"),
    };

    let args = adapter.launch_args(&target);
    assert_eq!(args["program"], json!("target/debug/simple"));
    assert_eq!(args["args"], json!(["--port", "8080"]));
    assert_eq!(args["cwd"], json!("work"));
    assert_eq!(args["env"], json!({"ALPHA": "1", "BETA": "two"}));
    assert_eq!(args["stopAtBeginningOfMainSubprogram"], json!(true));
}

#[test]
fn args_include_rust_pretty_printer_and_source_substitution_flags() {
    let adapter = GdbAdapter::with_rust_paths(
        Some(PathBuf::from("toolchain/lib/rustlib/etc")),
        Some("abc123".to_owned()),
        Some(PathBuf::from("toolchain/lib/rustlib/src/rust")),
    );

    assert_eq!(
        adapter.args(),
        vec![
            "-i",
            "dap",
            "-iex",
            "handle SIGTERM nostop pass",
            "--directory=toolchain/lib/rustlib/etc",
            "-iex",
            "add-auto-load-safe-path toolchain/lib/rustlib/etc",
            "-iex",
            "set substitute-path /rustc/abc123 toolchain/lib/rustlib/src/rust",
        ]
    );
}

#[test]
fn args_omit_substitute_path_when_commit_or_src_missing() {
    let adapter = GdbAdapter::with_rust_paths(
        Some(PathBuf::from("toolchain/lib/rustlib/etc")),
        None,
        Some(PathBuf::from("toolchain/lib/rustlib/src/rust")),
    );
    assert_eq!(
        adapter.args(),
        vec![
            "-i",
            "dap",
            "-iex",
            "handle SIGTERM nostop pass",
            "--directory=toolchain/lib/rustlib/etc",
            "-iex",
            "add-auto-load-safe-path toolchain/lib/rustlib/etc",
        ]
    );
}

#[test]
fn args_and_env_minimal_when_etc_dir_missing() {
    let adapter = GdbAdapter::with_rust_paths(None, Some("abc123".to_owned()), None);
    assert_eq!(
        adapter.args(),
        vec!["-i", "dap", "-iex", "handle SIGTERM nostop pass"]
    );
    assert!(adapter.adapter_env().is_empty());
}

#[test]
fn build_pythonpath_appends_to_existing_value() {
    let etc = Path::new("toolchain/lib/rustlib/etc");
    assert_eq!(
        gdb_adapter::build_pythonpath(None, etc),
        "toolchain/lib/rustlib/etc"
    );
    assert_eq!(
        gdb_adapter::build_pythonpath(Some(""), etc),
        "toolchain/lib/rustlib/etc"
    );
    assert_eq!(
        gdb_adapter::build_pythonpath(Some("/existing/py"), etc),
        "/existing/py:toolchain/lib/rustlib/etc"
    );
}

#[test]
fn adapter_env_sets_pythonpath_when_etc_dir_present() {
    let adapter =
        GdbAdapter::with_rust_paths(Some(PathBuf::from("toolchain/lib/rustlib/etc")), None, None);
    let env_entries = adapter.adapter_env();
    assert_eq!(env_entries.len(), 1);
    assert_eq!(env_entries[0].0, "PYTHONPATH");
    assert!(
        env_entries[0].1.ends_with("toolchain/lib/rustlib/etc"),
        "expected PYTHONPATH to end with etc dir, got {:?}",
        env_entries[0].1
    );
}

#[test]
fn gdb_adapter_reports_expected_metadata_and_factory_succeeds() {
    let adapter = adapter_for(BackendKind::Gdb).expect("gdb adapter should be registered");
    assert_eq!(adapter.kind(), BackendKind::Gdb);
    assert_eq!(adapter.command(), "gdb");
    assert_eq!(adapter.local_scope_names(), &["Arguments", "Locals"]);
}

#[test]
fn extract_frame_args_reads_only_arguments_scope_and_expands_children() {
    let (mut client, handle) = spawn_fake_client(|reader, writer| {
        let scopes_req = recv_json(reader).expect("expected scopes request");
        assert_eq!(scopes_req["command"], "scopes");
        assert_eq!(scopes_req["arguments"]["frameId"], 1);
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": scopes_req["seq"],
                "success": true,
                "command": "scopes",
                "body": {
                    "scopes": [
                        { "name": "Arguments", "variablesReference": 10 },
                        { "name": "Locals", "variablesReference": 20 }
                    ]
                }
            }),
        );

        let vars_req = recv_json(reader).expect("expected variables request");
        assert_eq!(vars_req["command"], "variables");
        assert_eq!(vars_req["arguments"]["variablesReference"], 10);
        send_json(
            writer,
            &json!({
                "seq": 2,
                "type": "response",
                "request_seq": vars_req["seq"],
                "success": true,
                "command": "variables",
                "body": {
                    "variables": [
                        { "name": "token", "value": "\"secret\"", "variablesReference": 0 },
                        { "name": "user", "value": "", "variablesReference": 30 }
                    ]
                }
            }),
        );

        let child_req = recv_json(reader).expect("expected child variables request");
        assert_eq!(child_req["command"], "variables");
        assert_eq!(child_req["arguments"]["variablesReference"], 30);
        send_json(
            writer,
            &json!({
                "seq": 3,
                "type": "response",
                "request_seq": child_req["seq"],
                "success": true,
                "command": "variables",
                "body": {
                    "variables": [
                        { "name": "id", "value": "42", "variablesReference": 0 }
                    ]
                }
            }),
        );
    });

    let adapter = GdbAdapter::with_rust_paths(None, None, None);
    let args = adapter
        .extract_frame_args(&mut client, 1)
        .expect("extract_frame_args should succeed");
    assert_eq!(
        args,
        vec![
            ("token".to_owned(), "\"secret\"".to_owned()),
            ("user".to_owned(), "{id: 42}".to_owned()),
        ]
    );
    handle.join().expect("fake adapter thread panicked");
}

#[test]
fn extract_frame_args_returns_empty_when_arguments_scope_missing() {
    let (mut client, handle) = spawn_fake_client(|reader, writer| {
        let scopes_req = recv_json(reader).expect("expected scopes request");
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": scopes_req["seq"],
                "success": true,
                "command": "scopes",
                "body": { "scopes": [{ "name": "Locals", "variablesReference": 20 }] }
            }),
        );
    });

    let adapter = GdbAdapter::with_rust_paths(None, None, None);
    let args = adapter
        .extract_frame_args(&mut client, 2)
        .expect("missing Arguments scope should return empty vec");
    assert!(args.is_empty());
    handle.join().expect("fake adapter thread panicked");
}
