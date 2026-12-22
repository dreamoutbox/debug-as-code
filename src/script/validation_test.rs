use std::str::FromStr;
use std::time::Duration;

use crate::script::BackendKind;
use crate::script::BreakLocation;
use crate::script::format_duration;
use crate::script::parse_backend;
use crate::script::parse_duration;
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
fn parse_duration_accepts_supported_units() {
    assert_eq!(
        parse_duration("500ms").expect("500ms"),
        Duration::from_millis(500)
    );
    assert_eq!(parse_duration("30s").expect("30s"), Duration::from_secs(30));
    assert_eq!(parse_duration("2m").expect("2m"), Duration::from_secs(120));
}

#[test]
fn parse_duration_rejects_invalid_specs() {
    let invalid = [
        "",
        "abc",
        "30",
        "0ms",
        "0s",
        "0m",
        "-5ms",
        "+5s",
        "1.5s",
        "10h",
        "ms",
        "s",
        "m",
        "999999999999999999m",
    ];
    for spec in invalid {
        assert!(
            parse_duration(spec).is_err(),
            "expected parse_duration({spec:?}) to fail"
        );
    }
}

#[test]
fn format_duration_picks_exact_largest_unit() {
    assert_eq!(format_duration(Duration::from_millis(500)), "500ms");
    assert_eq!(format_duration(Duration::from_millis(1500)), "1500ms");
    assert_eq!(format_duration(Duration::from_secs(30)), "30s");
    assert_eq!(format_duration(Duration::from_secs(90)), "90s");
    assert_eq!(format_duration(Duration::from_secs(120)), "2m");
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
