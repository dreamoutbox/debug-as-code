use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::json;

use crate::backend::BackendAdapter;
use crate::backend::BackendError;
use crate::backend::LldbAdapter;
use crate::backend::ResolvedTarget;
use crate::backend::adapter_for;
use crate::backend::parse_thread_info_return_value;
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
fn adapter_for_gdb_returns_unsupported_until_phase_7() {
    let err = match adapter_for(BackendKind::Gdb) {
        Ok(_) => panic!("gdb adapter should not be enabled yet"),
        Err(err) => err,
    };
    assert!(matches!(
        err,
        BackendError::UnsupportedBackend(BackendKind::Gdb)
    ));
}
