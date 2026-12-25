# dbac AI Agent Guide

`dbac` (Debug as Code) runs repeatable, scripted debugging sessions over the
Debug Adapter Protocol (DAP) using `.dbac` scripts written in the Starlark
dialect. Use it to start and stop target binaries, set breakpoints, inspect
locals and expressions, step through code, capture function return values,
trigger HTTP endpoints with `curl`, and assert expectations.

## Recommended AI Workflow

1. **Build the target binary with debuginfo and no optimizations**:
   - Rust: `[profile.dev]` with `debug = true` and `opt-level = 0`.
   - For tiny helper functions, add `#[inline(never)]` and wrap return values
     in `std::hint::black_box(...)` so breakpoints and return values survive.
2. **Write a focused `.dbac` script** using relative paths (resolved against
   the directory containing the `.dbac` file).
3. **Validate syntax and builtin arguments first**:
   ```sh
   dbac --check path/to/script.dbac
   ```
   Use `--format json` with `--check` to inspect planned actions as NDJSON.
4. **Execute with structured JSON output** for reliable parsing:
   ```sh
   dbac --format json path/to/script.dbac
   ```
   Pass `--backend gdb` to override the backend declared in `target(...)`.
   Pass `--verbose` when diagnosing DAP protocol issues (secrets remain
   redacted on stderr).
5. **Inspect exit codes and diagnostics**:
   - `0`: script completed successfully (or `--check` passed).
   - `1`: script parse, validation, evaluation, or `expect(...)` assertion
     error. When stopped at a breakpoint, `dbac` automatically dumps the stack
     trace and local variables before exiting.
   - `2`: debugger adapter, DAP, I/O, timeout, or Ctrl-C infrastructure error.

## CLI Reference

```sh
dbac [OPTIONS] <SCRIPT>
dbac --help-ai
```

| Flag | Description |
| --- | --- |
| `<SCRIPT>` | Path to the `.dbac` script file to execute. |
| `--check` | Parse and validate the script against stub builtins without launching a debugger. |
| `--format <text\|json>` | Output format: human-readable transcript (`text`, default) or NDJSON events (`json`). |
| `--verbose` | Dump raw DAP traffic to stderr (with registered secrets redacted). |
| `--backend <lldb\|gdb>` | Override the `backend` declared in `target(...)`. |
| `--help-ai` | Print this AI agent guide in Markdown and exit. |

## Builtin Reference

All relative paths in `target(...)` (`program`, `cwd`) and
`breakpoint("file:line")` resolve relative to the directory containing the
`.dbac` script. All timeout and sleep durations are positive integers in
milliseconds (`timeout_ms`, `duration_ms`).

```python
# Read environment variable `name`, or `default` if unset.
# Returns `str`. Fails in live mode if unset and no default is given.
port = env("PORT", default = "8080")

# Read required secret environment variable `name` and register it for redaction as `****`.
# Returns `str`.
password = secret_env("API_PASSWORD")

# Configure the debuggee binary, arguments, environment, working directory,
# backend ("lldb" or "gdb"), and default timeout in milliseconds (default 30000).
target(
    "../target/debug/my_app",
    args = ["--port", port],
    env = {"API_PASSWORD": password},
    cwd = None,
    backend = "lldb",
    timeout_ms = 15000,
)

# Register a breakpoint by "file:line" (positional or keyword) or function name.
# Pass exactly one of `location` or `function`.
breakpoint("../src/main.rs:27")
breakpoint(function = "my_app::handle_login")

# Spawn the debugger adapter, launch the target, register breakpoints, and start execution.
start()

# Poll `url` with curl until it succeeds or `timeout_ms` expires (uses target default if None).
wait_http("http://127.0.0.1:8080/health", timeout_ms = 5000)

# Pause script execution for `duration_ms` milliseconds.
sleep(250)

# Run a shell command synchronously via `sh -c`. Relative `cwd` resolves against script dir.
# Fails with exit code 1 on non-zero exit unless `check = False`.
# Returns `ShellResult` with `.exit_code`, `.stdout`, `.stderr`, and `.duration_ms`.
info = shell("echo hello", cwd = None, env = {}, timeout_ms = 5000, check = True)

# Spawn curl asynchronously with structured arguments.
# `body_json`, `body_text`, and `files` are mutually exclusive.
# Relative paths inside `files` resolve against script dir; bare paths become `file<N>=@<path>`.
# Returns a `Request` handle whose `.wait()` returns `Response`.
req = curl(
    url = "http://127.0.0.1:8080/login",
    method = "POST",
    headers = {"X-Trace": "abc"},
    body_json = {"remember": True},
    auth = "admin:" + password,
)
# Alternatives: body_text = "hello, world!" or files = ["a.jpg", "file2=@b.pdf"]

# Wait for the next breakpoint stop (optionally matching "file:line" and overriding timeout_ms).
# Returns a `Stop` value with `.file`, `.line`, and `.function`.
hit = wait_break("../src/main.rs:27", timeout_ms = 5000)

# Inspect the call stack (default limit 20). Returns `list[Frame]`.
frames = stack(limit = 5)
show_stack(limit = 5)

# Select an active frame by zero-based index or `Frame` object. Returns `Frame`.
# Resets to frame 0 automatically on step, wait_break, resume, start, and stop.
select_frame(1)
select_frame(frames[0])

# Evaluate `expr` in the currently selected frame and emit it to the reporter.
show("username")

# Evaluate `expr` in the currently selected frame and return its formatted value as `str`.
user_name = value("username")

# Emit or return variables from the selected frame's local scopes.
show_locals()
frame_locals = locals()

# Emit or return arguments for the selected frame.
show_args()
frame_args = args()

# Step over the current line and emit the new stop location.
step_over()

# Step into the call on the current line and emit the new stop location.
step_into()

# Step out of the current frame, emit and return the captured return value as `str`.
ret = step_out()

# Return the return value captured by the most recent `step_out()` (empty string if none).
prev = last_return()

# Continue target execution after a stop.
resume()

# Wait for a background curl request to finish.
# Returns `Response` with `.status`, `.body`, and `.duration_ms`.
resp = req.wait()

# Assert `cond` is true. Fails with exit code 1 and script location in live mode if false.
expect(resp.status == 200, "login should return HTTP 200")

# Stop the running target gracefully (default timeout_ms is 5000 before escalating to kill).
# Preserves `target` and `breakpoints` so `start()` can restart the target.
stop(timeout_ms = 2000)

# Force-kill the running target immediately.
stop(kill = True)
```

### Return Value Types

| Type | Attributes / Methods |
| --- | --- |
| `Stop` | `file` (`str`), `line` (`int`), `function` (`str`) |
| `Frame` | `index` (`int`), `function` (`str`), `file` (`str`), `line` (`int`), `column` (`int`) |
| `ShellResult` | `exit_code` (`int`), `stdout` (`str`), `stderr` (`str`), `duration_ms` (`int`) |
| `Request` | `.wait() -> Response` (waits for the background `curl` call to finish) |
| `Response` | `status` (`int`), `body` (`str`), `duration_ms` (`int`) |

In `--format text` mode, `dbac` engine lines are prefixed with `+++ ` (for
example `+++ START`, `+++ STOP`, `+++ STEP`, `+++ RETURN`, `+++ RESUME`,
`+++ STACK:`, `+++ FRAME #1`, `+++ ARGS:`, `+++ SHELL`), while script
`print(...)` output is unprefixed.

## Complete Examples

### 1. Capture a Function Return Value (Primitive or Struct)

```python
target(
    "../target/debug/return_value",
    backend = "lldb",
    timeout_ms = 15000,
)

breakpoint(function = "return_value::build_summary")

start()
wait_break()

result = step_out()
print("build_summary returned:", result)

resume()
```

For primitives (`i32`, `bool`, etc.) `step_out()` returns e.g. `"42"`. For
structs it returns pretty-printed fields such as
`{label:"score:42", total:42}` (`lldb`) or `{label: "score:42", total: 42}`
(`gdb`).

### 2. CLI Breakpoint, Variable Inspection, Stepping, and `last_return()`

```python
target(
    "../target/debug/cli_simple",
    backend = "lldb",
    timeout_ms = 15000,
)

breakpoint("../src/main.rs:27")
breakpoint(function = "cli_simple::compute_score")

start()

hit = wait_break("../src/main.rs:27")
print("stopped at:", hit.function, hit.file, hit.line)

show("user.name")
show("token")
note_val = value("note")
print("note value:", note_val)
show_locals()

step_into()
step_over()

compute_hit = wait_break()
print("compute stop:", compute_hit.function, compute_hit.line)

score_ret = step_out()
print("compute_score returned:", score_ret)
print("last_return:", last_return())

verify_ret = step_out()
print("verify_user returned:", verify_ret)

resume()
```

### 3. Web Server with `secret_env`, `wait_http`, Background `curl`, and `expect`

```python
USER = "admin"
PORT = env("PORT", default = "8080")
BASE_URL = env("BASE_URL", default = "http://localhost:8080")
PASSWORD = secret_env("API_PASSWORD")

target(
    "../target/debug/web_server",
    args = ["--port", PORT],
    env = {"EXPECTED_PASSWORD": PASSWORD},
    backend = "lldb",
    timeout_ms = 15000,
)

breakpoint(function = "web_server::verify_login")

start()
wait_http(BASE_URL + "/health")

login = curl(url = BASE_URL + "/login", method = "POST", auth = USER + ":" + PASSWORD)

hit = wait_break()
print("stopped in:", hit.function, hit.file, hit.line)
show("username")
resume()

resp = login.wait()
expect(resp.status == 200, "login should return HTTP 200")
expect("token" in resp.body, "login response body should include token")
print("login status:", resp.status)
```

### 4. Loop Firing Multiple Requests

```python
USER = "admin"
PORT = env("PORT", default = "8080")
BASE_URL = env("BASE_URL", default = "http://localhost:8080")
PASSWORD = secret_env("API_PASSWORD")

target(
    "../target/debug/web_server",
    args = ["--port", PORT],
    env = {"EXPECTED_PASSWORD": PASSWORD},
    backend = "lldb",
    timeout_ms = 15000,
)

breakpoint(function = "web_server::verify_login")

start()
wait_http(BASE_URL + "/health")

for attempt in range(3):
    req = curl(url = BASE_URL + "/login", method = "POST", auth = USER + ":" + PASSWORD)
    hit = wait_break()
    print("iteration", attempt + 1, "stopped in:", hit.function)
    show("username")
    resume()

    resp = req.wait()
    expect(resp.status == 200, "iteration " + str(attempt + 1) + " should return HTTP 200")
    print("iteration", attempt + 1, "status:", resp.status)
```

### 5. Start, Graceful Stop, Restart, and Force-Kill

```python
target(
    "../target/debug/start_stop",
    backend = "lldb",
    timeout_ms = 15000,
)

breakpoint(function = "start_stop::tick")

# First run: break, inspect, resume, then stop gracefully.
start()
hit = wait_break()
print("first run stopped in:", hit.function)
show("step")
resume()
stop(timeout_ms = 2000)

# Second run: restart (reuses target and breakpoints), then force-kill immediately.
start()
hit = wait_break()
print("second run stopped in:", hit.function)
show("step")
stop(kill = True)
```

## NDJSON Output Events (`--format json`)

With `--format json`, `dbac` writes one JSON object per line with an `"event"`
discriminator field:

| Event | Fields |
| --- | --- |
| `target_start` | `program` |
| `target_stop` | `killed`, `escalated` |
| `stop` | `file`, `line`, `function` |
| `show` | `expr`, `value` |
| `locals` | `variables` (array of `{name, value}`) |
| `step` | `kind`, `file`, `line`, `function` |
| `return_value` | `value` |
| `resume` | (none) |
| `print` | `text` |
| `info` | `message` |
| `error` | `message` |
| `stack_trace` | `frames` (array of strings) |
| `frame` | `index`, `file`, `line`, `function` |
| `args` | `variables` (array of `{name, value}`) |
| `shell` | `command`, `exit_code`, `duration_ms` |
| `action` | `action` (emitted only in `--check` mode) |

## Secret Masking

Values loaded with `secret_env(name)` are passed unmodified to the target
process environment and `curl`, while every output channel replaces them with
`****`:

- Text reporter stdout output
- NDJSON reporter stdout output (`--format json`)
- Starlark `print()` output
- Verbose DAP protocol logs on stderr (`--verbose`)
- Error messages emitted by `dbac`

## Critical Rules and Pitfalls for AI Agents

- **Always use integer milliseconds** for `timeout_ms` and `duration_ms`
  (for example `timeout_ms = 15000`, `sleep(250)`). String durations like
  `"15s"` are rejected.
- **Do not name variables `stop`**: use `hit = wait_break()` instead of
  `stop = wait_break()`, otherwise the variable shadows the `stop()` builtin.
- **Use fully-qualified Rust function names** in `breakpoint(function = ...)`
  (for example `"my_crate::verify_login"`) so both `gdb` 15+ and `lldb-dap`
  resolve them reliably. Bare names can stay pending on `gdb`.
- **Relative paths resolve relative to the script file**, not the shell's
  current working directory.
- **Compile targets unoptimized with debuginfo** (`debug = true`,
  `opt-level = 0`) so locals, stepping, and return values are reliable.
- **Starlark differences from Python**:
  - No `import` statements.
  - No classes or `try` / `except` / `raise`.
  - No `while` loops (use `for ... in range(...)` or iterate over lists).
  - No f-strings (use `+`, `%`, or `"{}".format(...)`).
- **Loopback HTTP proxy bypass**: in environments with `http_proxy` set, pass
  `NO_PROXY=127.0.0.1,localhost no_proxy=127.0.0.1,localhost` so `curl` and
  `wait_http` hit local servers directly.
- **Restarting a server on the same port**: call `stop()` (or
  `stop(kill = True)`) before calling `start()` again so the previous debuggee
  releases its port cleanly.
- **Never run `lldb-dap --version`**: `lldb-dap` ignores `--version` and hangs
  waiting on stdin.
