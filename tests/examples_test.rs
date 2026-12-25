use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::process::Output;

const EXAMPLE_SECRET: &str = "examples-test-secret-77";

fn ensure_fixture_built(name: &str) {
    let binary_path = format!("examples/{name}/target/debug/{name}");
    if Path::new(&binary_path).is_file() {
        return;
    }
    let manifest_path = format!("examples/{name}/Cargo.toml");
    let status = Command::new("cargo")
        .args(["build", "--manifest-path", &manifest_path])
        .status()
        .expect("failed to invoke cargo build for example");
    assert!(
        status.success(),
        "building {manifest_path} failed with status {status:?}"
    );
}

fn free_ephemeral_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("failed to bind ephemeral port");
    let port = listener
        .local_addr()
        .expect("listener should have local address")
        .port();
    drop(listener);
    port
}

fn dbac_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dbac"))
}

fn run_web_example(script_path: &str) -> (Output, String, String) {
    ensure_fixture_built("web_server");
    let port = free_ephemeral_port();
    let base_url = format!("http://127.0.0.1:{port}");

    let output = dbac_cmd()
        .arg(script_path)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .env("PORT", port.to_string())
        .env("BASE_URL", &base_url)
        .env("API_PASSWORD", EXAMPLE_SECRET)
        .output()
        .expect("failed to execute dbac against web example");

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (output, stdout, stderr)
}

#[test]
fn examples_pass_check_mode() {
    for script in [
        "examples/cli_simple/dbacs/cli_simple.dbac",
        "examples/curl/dbacs/curl.dbac",
        "examples/return_value/dbacs/primitive_return.dbac",
        "examples/return_value/dbacs/struct_return.dbac",
        "examples/rust_string/dbacs/string.dbac",
        "examples/shell/dbacs/shell.dbac",
        "examples/stack_frames/dbacs/stack_frames.dbac",
        "examples/start_stop/dbacs/start_stop.dbac",
        "examples/start_stop/dbacs/stop_kill.dbac",
        "examples/web_server/dbacs/web_login.dbac",
        "examples/web_server/dbacs/web_loop.dbac",
        "examples/web_server/dbacs/web_restart.dbac",
    ] {
        let output = dbac_cmd()
            .args(["--check", script])
            .output()
            .expect("failed to execute dbac --check");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "dbac --check {script} exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
    }
}

#[test]
fn example_cli_simple_runs_end_to_end() {
    ensure_fixture_built("cli_simple");

    let output = dbac_cmd()
        .arg("examples/cli_simple/dbacs/cli_simple.dbac")
        .output()
        .expect("failed to execute examples/cli_simple/dbacs/cli_simple.dbac");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "examples/cli_simple/dbacs/cli_simple.dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stdout.contains("compute_score returned: 35"),
        "expected compute_score return value 35 in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("last_return: 35"),
        "expected last_return 35 in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("allowed") && stdout.contains("score") && stdout.contains("reason"),
        "expected AuthResult fields in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("hello alice (level-3, tags=3)"),
        "expected AuthResult reason string in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("+++ RESUME"),
        "expected +++ RESUME event in stdout:\n{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|line| line.starts_with("compute_score returned: 35")),
        "script print() output should not be prefixed with +++:\n{stdout}"
    );
}

#[test]
fn example_web_login_runs_end_to_end() {
    let (output, stdout, stderr) = run_web_example("examples/web_server/dbacs/web_login.dbac");
    assert!(
        output.status.success(),
        "examples/web_server/dbacs/web_login.dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stdout.contains("username = \"admin\""),
        "expected username local in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("verify_login"),
        "expected verify_login stop in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("login status: 200"),
        "expected login status 200 in stdout:\n{stdout}"
    );
    assert!(
        !stdout.contains(EXAMPLE_SECRET),
        "secret leaked in stdout:\n{stdout}"
    );
    assert!(
        !stderr.contains(EXAMPLE_SECRET),
        "secret leaked in stderr:\n{stderr}"
    );
}

#[test]
fn example_web_loop_runs_end_to_end() {
    let (output, stdout, stderr) = run_web_example("examples/web_server/dbacs/web_loop.dbac");
    assert!(
        output.status.success(),
        "examples/web_server/dbacs/web_loop.dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    for iteration in 1..=3 {
        let marker = format!("iteration {iteration} status: 200");
        assert!(
            stdout.contains(&marker),
            "expected '{marker}' in stdout:\n{stdout}"
        );
    }
    let username_hits = stdout.matches("username = \"admin\"").count();
    assert_eq!(
        username_hits, 3,
        "expected 3 username inspections across loop iterations, got {username_hits}:\n{stdout}"
    );
    assert!(
        !stdout.contains(EXAMPLE_SECRET),
        "secret leaked in stdout:\n{stdout}"
    );
    assert!(
        !stderr.contains(EXAMPLE_SECRET),
        "secret leaked in stderr:\n{stderr}"
    );
}

#[test]
fn example_web_restart_runs_end_to_end() {
    let (output, stdout, stderr) = run_web_example("examples/web_server/dbacs/web_restart.dbac");
    assert!(
        output.status.success(),
        "examples/web_server/dbacs/web_restart.dbac exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stdout.contains("+++ STOP_TARGET graceful") && stdout.contains("+++ STOP_TARGET killed"),
        "expected graceful and killed target stop events in stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("restart cycle completed"),
        "expected restart completion message in stdout:\n{stdout}"
    );
    assert!(
        !stdout.contains(EXAMPLE_SECRET) && !stderr.contains(EXAMPLE_SECRET),
        "secret leaked in web_restart output"
    );
}

#[test]
fn example_start_stop_runs_on_lldb_and_gdb() {
    ensure_fixture_built("start_stop");

    for backend in ["lldb", "gdb"] {
        let start_stop_script = "examples/start_stop/dbacs/start_stop.dbac";
        let output = dbac_cmd()
            .args(["--backend", backend, start_stop_script])
            .output()
            .expect("failed to execute start_stop example");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{start_stop_script} ({backend}) exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("+++ STOP_TARGET graceful")
                && stdout.contains("+++ STOP_TARGET killed")
                && stdout.contains("start_stop example finished"),
            "{start_stop_script} ({backend}) unexpected stdout:\n{stdout}"
        );

        let kill_script = "examples/start_stop/dbacs/stop_kill.dbac";
        let kill_output = dbac_cmd()
            .args(["--backend", backend, kill_script])
            .output()
            .expect("failed to execute stop_kill example");
        let kill_stdout = String::from_utf8_lossy(&kill_output.stdout);
        let kill_stderr = String::from_utf8_lossy(&kill_output.stderr);
        assert!(
            kill_output.status.success(),
            "{kill_script} ({backend}) exited with {:?}\nstdout:\n{kill_stdout}\nstderr:\n{kill_stderr}",
            kill_output.status
        );
        assert!(
            kill_stdout.contains("+++ STOP_TARGET killed"),
            "{kill_script} ({backend}) expected +++ STOP_TARGET killed in stdout:\n{kill_stdout}"
        );
    }
}

#[test]
fn example_return_value_primitive_runs_on_lldb_and_gdb() {
    ensure_fixture_built("return_value");
    let script = "examples/return_value/dbacs/primitive_return.dbac";

    for backend in ["lldb", "gdb"] {
        let output = dbac_cmd()
            .args(["--backend", backend, script])
            .output()
            .expect("failed to execute primitive_return example");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{script} ({backend}) exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("add returned: 42"),
            "{script} ({backend}) expected 'add returned: 42' in stdout:\n{stdout}"
        );
    }
}

#[test]
fn example_return_value_struct_runs_on_lldb_and_gdb() {
    ensure_fixture_built("return_value");
    let script = "examples/return_value/dbacs/struct_return.dbac";

    for backend in ["lldb", "gdb"] {
        let output = dbac_cmd()
            .args(["--backend", backend, script])
            .output()
            .expect("failed to execute struct_return example");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{script} ({backend}) exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("build_summary returned:"),
            "{script} ({backend}) expected 'build_summary returned:' in stdout:\n{stdout}"
        );
        assert!(
            stdout.contains("score:42") && stdout.contains("42"),
            "{script} ({backend}) expected Summary fields (score:42, 42) in stdout:\n{stdout}"
        );
    }
}

#[test]
fn example_rust_string_runs_on_lldb_and_gdb() {
    ensure_fixture_built("rust_string");
    let script = "examples/rust_string/dbacs/string.dbac";

    for backend in ["lldb", "gdb"] {
        let output = dbac_cmd()
            .args(["--backend", backend, script])
            .output()
            .expect("failed to execute rust_string example");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{script} ({backend}) exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("+++ START "),
            "{script} ({backend}) expected +++ START in stdout:\n{stdout}"
        );
        assert!(
            stdout.contains("+++ STOP "),
            "{script} ({backend}) expected +++ STOP in stdout:\n{stdout}"
        );
        assert!(
            stdout.contains("+++ RETURN \"Hello, abc!\""),
            "{script} ({backend}) expected +++ RETURN \"Hello, abc!\" in stdout:\n{stdout}"
        );
        assert!(
            stdout
                .lines()
                .any(|line| line == "my_string_fn out: \"Hello, abc!\""),
            "{script} ({backend}) expected unprefixed 'my_string_fn out: \"Hello, abc!\"' in stdout:\n{stdout}"
        );
        assert!(
            stdout.contains("+++ RESUME") && stdout.contains("+++ STOP_TARGET graceful"),
            "{script} ({backend}) expected +++ RESUME and +++ STOP_TARGET graceful in stdout:\n{stdout}"
        );
        assert!(
            !stdout.contains("\"Hello, abc!\" {"),
            "{script} ({backend}) unexpected trailing '{{' in stdout:\n{stdout}"
        );
    }
}

#[test]
fn example_stack_frames_runs_on_lldb_and_gdb() {
    ensure_fixture_built("stack_frames");
    let script = "examples/stack_frames/dbacs/stack_frames.dbac";

    for backend in ["lldb", "gdb"] {
        let output = dbac_cmd()
            .args(["--backend", backend, script])
            .output()
            .expect("failed to execute stack_frames example");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{script} ({backend}) exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            output.status
        );
        assert!(
            stdout.contains("+++ STACK:")
                && stdout.contains("+++ FRAME #1 ")
                && stdout.contains("+++ base = 30")
                && stdout.contains("selected: 1 stack_frames::outer"),
            "{script} ({backend}) unexpected stdout:\n{stdout}"
        );
    }
}

#[test]
fn example_shell_runs_end_to_end() {
    let script = "examples/shell/dbacs/shell.dbac";
    let output = dbac_cmd()
        .arg(script)
        .output()
        .expect("failed to execute shell example");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{script} exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stdout.contains("stdout: hello from shell")
            && stdout.contains("env stdout: hi dbac")
            && stdout.contains("failed exit_code: 3"),
        "{script} unexpected stdout:\n{stdout}"
    );
}

#[test]
fn example_curl_runs_end_to_end() {
    let binary = Path::new("examples/curl/target/debug/curl_demo");
    if !binary.is_file() {
        let status = Command::new("cargo")
            .args(["build", "--manifest-path", "examples/curl/Cargo.toml"])
            .status()
            .expect("failed to invoke cargo build for curl example");
        assert!(
            status.success(),
            "building examples/curl/Cargo.toml failed with status {status:?}"
        );
    }
    let port = free_ephemeral_port();
    let base_url = format!("http://127.0.0.1:{port}");
    let script = "examples/curl/dbacs/curl.dbac";

    let output = dbac_cmd()
        .arg(script)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .env("PORT", port.to_string())
        .env("BASE_URL", &base_url)
        .output()
        .expect("failed to execute curl example");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{script} exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status
    );
    assert!(
        stdout.contains("GET: 200 ok")
            && stdout.contains("JSON: 200")
            && stdout.contains("x-demo=1")
            && stdout.contains(r#"{"key":"value"}"#)
            && stdout.contains("TEXT: 200")
            && stdout.contains("hello, world!")
            && stdout.contains("FILES: 200")
            && stdout.contains("name=\"file1\"")
            && stdout.contains("name=\"doc\"")
            && stdout.contains("hello from sample.txt"),
        "{script} unexpected stdout:\n{stdout}"
    );
}
