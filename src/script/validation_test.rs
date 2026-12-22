use std::str::FromStr;
use std::time::Duration;

use crate::script::BackendKind;
use crate::script::BreakLocation;
use crate::script::parse_backend;
use crate::script::parse_duration_ms;
use crate::script::parse_file_line;

#[test]
fn parse_file_line_accepts_relative_and_colon_paths() {
    let simple = parse_file_line("src/auth.rs:42").expect("valid file:line should parse");
    assert_eq!(
        simple,
        BreakLocation::FileLine {
            file: "src/auth.rs".to_owned(),
            line: 42,
        }
    );

    let windows =
        parse_file_line(r"C:\src\main.rs:7").expect("windows drive path with line should parse");
    assert_eq!(
        windows,
        BreakLocation::FileLine {
            file: r"C:\src\main.rs".to_owned(),
            line: 7,
        }
    );

    let extra_colon =
        parse_file_line("dir:name/file.rs:12").expect("path containing colon should parse");
    assert_eq!(
        extra_colon,
        BreakLocation::FileLine {
            file: "dir:name/file.rs".to_owned(),
            line: 12,
        }
    );
}

#[test]
fn parse_file_line_rejects_invalid_specs() {
    let invalid = [
        "",
        "src/main.rs",
        ":42",
        "   :42",
        "src/main.rs:",
        "src/main.rs:0",
        "src/main.rs:-5",
        "src/main.rs:+5",
        "src/main.rs:abc",
        "src/main.rs:99999999999999",
    ];
    for spec in invalid {
        assert!(
            parse_file_line(spec).is_err(),
            "expected parse_file_line({spec:?}) to fail"
        );
    }
}

#[test]
fn parse_duration_ms_accepts_positive_integers() {
    assert_eq!(parse_duration_ms(1).expect("1ms"), Duration::from_millis(1));
    assert_eq!(
        parse_duration_ms(500).expect("500ms"),
        Duration::from_millis(500)
    );
    assert_eq!(
        parse_duration_ms(30_000).expect("30000ms"),
        Duration::from_secs(30)
    );
}

#[test]
fn parse_duration_ms_rejects_zero_and_negative() {
    for ms in [0, -1, -500] {
        assert!(
            parse_duration_ms(ms).is_err(),
            "expected parse_duration_ms({ms}) to fail"
        );
    }
}

#[test]
fn parse_backend_accepts_known_and_rejects_unknown() {
    assert_eq!(parse_backend("lldb").expect("lldb"), BackendKind::Lldb);
    assert_eq!(parse_backend("gdb").expect("gdb"), BackendKind::Gdb);
    assert_eq!(
        BackendKind::from_str("lldb").expect("from_str lldb"),
        BackendKind::Lldb
    );
    assert_eq!(
        BackendKind::from_str("gdb").expect("from_str gdb"),
        BackendKind::Gdb
    );

    let err = parse_backend("windbg").expect_err("windbg should be rejected");
    let message = err.to_string();
    assert!(
        message.contains("lldb") && message.contains("gdb"),
        "error message should list valid backends, got: {message}"
    );
}
