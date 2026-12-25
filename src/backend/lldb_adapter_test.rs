use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::json;

use crate::backend::BackendAdapter;
use crate::backend::LldbAdapter;
use crate::backend::ResolvedTarget;
use crate::backend::parse_frame_variables;
use crate::backend::parse_thread_info_return_value;
use crate::backend::termination_test::recv_json;
use crate::backend::termination_test::send_json;
use crate::backend::termination_test::spawn_fake_client;
use crate::script::BackendKind;

#[test]
fn parses_primitive_return_value_from_thread_info() {
    let output = "\
(lldb) thread info
thread #1: tid = 104, 0x0000555555559231 simple`simple::verify_user, stop reason = step out
Return value: (int) $0 = 35
";
    assert_eq!(
        parse_thread_info_return_value(output),
        Some("35".to_owned())
    );
}

#[test]
fn parses_struct_return_value_from_thread_info() {
    let output = "\
(lldb) thread info
thread #1: tid = 114, 0x0000555555559512 simple`simple::main, stop reason = step out
Return value: (simple::auth_result::AuthResult) $0 = {allowed:true, reason:\"hello alice (level-3, tags=3)\", score:35}
";
    assert_eq!(
        parse_thread_info_return_value(output),
        Some("{allowed:true, reason:\"hello alice (level-3, tags=3)\", score:35}".to_owned())
    );
}

#[test]
fn parses_string_summary_with_child_block() {
    let output = "\
(lldb) thread info
thread #1: tid = 112, 0x0000555555569fef rust_string`rust_string::main at main.rs:6:25, stop reason = step out
Return value: (alloc::string::String) $0 = \"Hello, abc!\" {
  vec = size=11 {
    buf = {inner:{ptr:{pointer:\"Hello, abc!\"}, cap:{0:16}, alloc:{}}, _marker:{}}
    len = 11
  }
}
";
    assert_eq!(
        parse_thread_info_return_value(output),
        Some("\"Hello, abc!\"".to_owned())
    );
}

#[test]
fn parses_option_and_vec_summaries_with_child_blocks() {
    let option_output = "\
Return value: (core::option::Option<alloc::string::String>) $0 = Some(\"x\") {
  0 = \"x\"
}
";
    assert_eq!(
        parse_thread_info_return_value(option_output),
        Some("Some(\"x\")".to_owned())
    );

    let vec_output = "\
Return value: (alloc::vec::Vec<i32>) $0 = size=3 {
  [0] = 1
  [1] = 2
  [2] = 3
}
";
    assert_eq!(
        parse_thread_info_return_value(vec_output),
        Some("size=3".to_owned())
    );

    let quoted_brace_output =
        "Return value: (alloc::string::String) $0 = \"hello { world\" {\n  len = 13\n}\n";
    assert_eq!(
        parse_thread_info_return_value(quoted_brace_output),
        Some("\"hello { world\"".to_owned())
    );
}

#[test]
fn collapses_multiline_struct_without_summary() {
    let output = "\
thread #1: tid = 114, stop reason = step out
Return value: (demo::Pair) $0 = {
  left = 1
  right = \"ok\"
}
";
    assert_eq!(
        parse_thread_info_return_value(output),
        Some("{left = 1, right = \"ok\"}".to_owned())
    );
}

#[test]
fn returns_none_when_thread_info_has_no_return_value() {
    let output = "thread #1: tid = 104, stop reason = breakpoint 1.1\n";
    assert_eq!(parse_thread_info_return_value(output), None);
}

#[test]
fn returns_remainder_when_return_value_has_no_equals_separator() {
    let output = "Return value: (unit) ()\n";
    assert_eq!(
        parse_thread_info_return_value(output),
        Some("(unit) ()".to_owned())
    );
}

#[test]
fn launch_args_formats_env_as_array_and_includes_init_commands() {
    let adapter = LldbAdapter::with_lookup_script(Some(PathBuf::from(
        "toolchain/lib/rustlib/etc/lldb_lookup.py",
    )));
    let target = ResolvedTarget {
        program: PathBuf::from("/tmp/bin/simple"),
        args: vec!["--flag".to_owned()],
        env: BTreeMap::from([
            ("ALPHA".to_owned(), "1".to_owned()),
            ("BETA".to_owned(), "two".to_owned()),
        ]),
        cwd: PathBuf::from("/tmp/work"),
    };

    let args = adapter.launch_args(&target);
    assert_eq!(args["program"], json!("/tmp/bin/simple"));
    assert_eq!(args["args"], json!(["--flag"]));
    assert_eq!(args["cwd"], json!("/tmp/work"));
    assert_eq!(args["env"], json!(["ALPHA=1", "BETA=two"]));
    assert_eq!(args["stopOnEntry"], json!(false));
    assert_eq!(
        args["postRunCommands"],
        json!(["process handle SIGTERM -p true -s false"])
    );
    assert_eq!(
        args["initCommands"],
        json!(["command script import \"toolchain/lib/rustlib/etc/lldb_lookup.py\""])
    );
}

#[test]
fn launch_args_omits_init_commands_when_lookup_script_missing() {
    let adapter = LldbAdapter::with_lookup_script(None);
    let target = ResolvedTarget {
        program: PathBuf::from("simple"),
        args: Vec::new(),
        env: BTreeMap::new(),
        cwd: PathBuf::from("."),
    };

    let args = adapter.launch_args(&target);
    assert!(args.get("initCommands").is_none());
    assert_eq!(args["env"], json!([]));
}

#[test]
fn lldb_adapter_reports_expected_metadata() {
    let adapter = LldbAdapter::with_lookup_script(None);
    assert_eq!(adapter.kind(), BackendKind::Lldb);
    assert_eq!(adapter.command(), "lldb-dap");
    assert!(adapter.args().is_empty());
    assert!(adapter.adapter_env().is_empty());
    assert_eq!(adapter.local_scope_names(), &["Locals"]);
}

#[test]
fn parses_frame_variables_with_summaries_and_multiline_blocks() {
    let output = "\
(lldb) frame variable --no-locals
(cli_simple::user::User *) user = 0x00007fffffffb298 {id:42, name:\"alice\", roles:size=2}
(alloc::string::String) token = \"secret-token\" {
  [0] = 's'
  [1] = 'e'
}
(core::option::Option<alloc::string::String>) note = Some(\"level-3\") {
  0 = \"level-3\"
}
(demo::Pair) pair = {
  left = 1
  right = \"ok\"
}
(int) level = 3
";
    assert_eq!(
        parse_frame_variables(output),
        vec![
            (
                "user".to_owned(),
                "0x00007fffffffb298 {id:42, name:\"alice\", roles:size=2}".to_owned()
            ),
            ("token".to_owned(), "\"secret-token\"".to_owned()),
            ("note".to_owned(), "Some(\"level-3\")".to_owned()),
            ("pair".to_owned(), "{left = 1, right = \"ok\"}".to_owned()),
            ("level".to_owned(), "3".to_owned()),
        ]
    );
}

#[test]
fn parses_empty_or_error_frame_variable_output() {
    assert!(parse_frame_variables("(lldb) frame variable --no-locals\n").is_empty());
    assert!(
        parse_frame_variables("(lldb) frame variable --no-locals\nerror: no active frame\n")
            .is_empty()
    );
}

#[test]
fn extract_frame_args_selects_frame_via_scopes_before_repl_eval() {
    let (mut client, handle) = spawn_fake_client(|reader, writer| {
        let scopes_req = recv_json(reader).expect("expected scopes request");
        assert_eq!(scopes_req["command"], "scopes");
        assert_eq!(scopes_req["arguments"]["frameId"], 524289);
        send_json(
            writer,
            &json!({
                "seq": 1,
                "type": "response",
                "request_seq": scopes_req["seq"],
                "success": true,
                "command": "scopes",
                "body": { "scopes": [{ "name": "Locals", "variablesReference": 1 }] }
            }),
        );

        let eval_req = recv_json(reader).expect("expected evaluate request");
        assert_eq!(eval_req["command"], "evaluate");
        assert_eq!(
            eval_req["arguments"]["expression"],
            "frame variable --no-locals"
        );
        assert_eq!(eval_req["arguments"]["frameId"], 524289);
        assert_eq!(eval_req["arguments"]["context"], "repl");
        send_json(
            writer,
            &json!({
                "seq": 2,
                "type": "response",
                "request_seq": eval_req["seq"],
                "success": true,
                "command": "evaluate",
                "body": {
                    "result": "(lldb) frame variable --no-locals\n(alloc::string::String) token = \"secret\" {\n  [0] = 's'\n}\n(int) level = 3\n",
                    "variablesReference": 0
                }
            }),
        );
    });

    let adapter = LldbAdapter::with_lookup_script(None);
    let args = adapter
        .extract_frame_args(&mut client, 524289)
        .expect("extract_frame_args should succeed");
    assert_eq!(
        args,
        vec![
            ("token".to_owned(), "\"secret\"".to_owned()),
            ("level".to_owned(), "3".to_owned()),
        ]
    );
    handle.join().expect("fake adapter thread panicked");
}
