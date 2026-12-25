# dbac (Debug as Code)

`dbac` executes scripted debugging sessions over the Debug Adapter Protocol
(DAP) using `.dbac` scripts written in Starlark. Define targets, breakpoints,
stepping, variable inspection, concurrent HTTP requests, and assertions in a
repeatable script that runs locally or in CI with text or NDJSON output.

## Prerequisites

- **Rust toolchain (`rustc` / `cargo`)**: build `dbac` and debug binaries
  (debuginfo enabled, `opt-level = 0` for reliable locals and stepping).
- **Debugger adapter**:
  - `lldb-dap` (LLVM 19+ verified; default backend), and/or
  - `gdb` 15+ (invoked as `gdb -i dap`).
- **`curl`**: required by `curl(...)` in scripts.
- **`cargo-nextest`**: required to run the test suite via `./scripts/test.sh`.

## Installation

Prebuilt binaries are published to GitHub Releases when a `v*` tag is pushed:

| Platform | Target |
| --- | --- |
| Linux (x86_64) | `x86_64-unknown-linux-gnu` |
| macOS (Apple Silicon) | `aarch64-apple-darwin` |
| macOS (Intel) | `x86_64-apple-darwin` |

Install the latest release with [scripts/install.sh](scripts/install.sh) (auto-detects
OS/architecture, verifies the SHA-256 checksum, and installs `dbac` into
`$HOME/.local/bin`):

```sh
curl -fsSL https://raw.githubusercontent.com/dreamoutbox/debug-as-code/main/scripts/install.sh | sh
```

Pin a version or override the install directory:

```sh
curl -fsSL https://raw.githubusercontent.com/dreamoutbox/debug-as-code/main/scripts/install.sh | VERSION=v0.1.0 sh

curl -fsSL https://raw.githubusercontent.com/dreamoutbox/debug-as-code/main/scripts/install.sh | INSTALL_DIR="$HOME/bin" sh
```

If `$HOME/.local/bin` is not on your `PATH`, add it to your shell profile
(`~/.bashrc` or `~/.zshrc`):

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Verify the installation:

```sh
dbac --help
```

Note for Ubuntu 24.04 (`lldb-19`): if `lldb-dap` is installed as
`/usr/bin/lldb-dap-19`, expose it on `PATH` with:

```sh
ln -sf /usr/bin/lldb-dap-19 "$HOME/.local/bin/lldb-dap"
```

## Build and Test

```sh
./scripts/build.sh           # Build dbac and all targets
./scripts/fixtures-build.sh  # Build test/example fixture binaries
./scripts/lint.sh            # Run cargo fmt --check and clippy (-D warnings)
./scripts/test.sh            # Run nextest (--test-threads 1 --fail-fast) and doctests
```

## Quickstart

Each example under `examples/<name>/` is a self-contained Rust crate with its
scripts in `dbacs/` and a `debug.sh` helper that builds (if needed) and runs
`dbac` (relative paths inside `.dbac` scripts resolve relative to the script
file):

```
examples/
  cli_simple/      # CLI target with breakpoints, stepping, and inspection
    dbacs/cli_simple.dbac
    debug.sh
  curl/            # Structured curl() demo against a zero-dep echo server
    dbacs/curl.dbac
    sample.txt
    debug.sh
  return_value/    # Minimal primitive and struct return-value capture
    dbacs/primitive_return.dbac
    dbacs/struct_return.dbac
    debug.sh
  rust_string/     # String return-value capture without trailing LLDB block brace
    dbacs/string.dbac
    debug.sh
  shell/           # Synchronous shell() command execution demo
    dbacs/shell.dbac
    debug.sh
  stack_frames/    # Minimal stack frame inspection and caller-frame selection
    dbacs/stack_frames.dbac
    debug.sh
  start_stop/      # Start, graceful stop, restart, and stop(kill = True)
    dbacs/start_stop.dbac
    dbacs/stop_kill.dbac
    debug.sh
  web_server/      # Axum server triggered with background curl requests
    dbacs/web_login.dbac
    dbacs/web_loop.dbac
    dbacs/web_restart.dbac
    debug.sh
```

Run via each example's `debug.sh` helper:

```sh
# CLI debugging example (lldb-dap by default)
./examples/cli_simple/debug.sh
./examples/cli_simple/debug.sh --backend gdb

# Minimal stack frame inspection example
./examples/stack_frames/debug.sh
./examples/stack_frames/debug.sh --backend gdb

# Minimal shell() and structured curl() examples
./examples/shell/debug.sh
./examples/curl/debug.sh

# Minimal return-value examples (primitive, struct, and String)
./examples/return_value/debug.sh
./examples/return_value/debug.sh struct_return
./examples/return_value/debug.sh struct_return --backend gdb
./examples/rust_string/debug.sh
./examples/rust_string/debug.sh --backend gdb

# Start, graceful stop, restart, and force-kill examples
./examples/start_stop/debug.sh
./examples/start_stop/debug.sh stop_kill
./examples/start_stop/debug.sh start_stop --backend gdb

# Web server login, loop, and start/stop/restart examples (defaults API_PASSWORD=demo-secret)
./examples/web_server/debug.sh
./examples/web_server/debug.sh web_loop
./examples/web_server/debug.sh web_restart
```

Or build once and invoke `dbac` directly:

```sh
./scripts/build.sh
./scripts/fixtures-build.sh

# Validate syntax and builtin arguments without launching a debugger
./target/debug/dbac --check examples/cli_simple/dbacs/cli_simple.dbac

# Run directly (or override the backend with --backend gdb)
./target/debug/dbac examples/cli_simple/dbacs/cli_simple.dbac
./target/debug/dbac --backend gdb examples/cli_simple/dbacs/cli_simple.dbac

# Return-value examples
./target/debug/dbac examples/return_value/dbacs/primitive_return.dbac
./target/debug/dbac examples/return_value/dbacs/struct_return.dbac

# Web server examples (secrets come from the environment)
API_PASSWORD=demo-secret ./target/debug/dbac examples/web_server/dbacs/web_login.dbac
API_PASSWORD=demo-secret ./target/debug/dbac examples/web_server/dbacs/web_loop.dbac
API_PASSWORD=demo-secret ./target/debug/dbac examples/web_server/dbacs/web_restart.dbac

# Emit structured NDJSON output for CI
./target/debug/dbac --format json examples/cli_simple/dbacs/cli_simple.dbac
```

## CLI Reference

```sh
dbac [OPTIONS] <SCRIPT>
```

| Flag | Description |
| --- | --- |
| `<SCRIPT>` | Path to the `.dbac` script file to execute. |
| `--check` | Parse and validate the script against stub builtins without launching a debugger. |
| `--format <text\|json>` | Output format: human-readable transcript (`text`, default) or NDJSON events (`json`). |
| `--verbose` | Dump raw DAP traffic to stderr (with registered secrets redacted). |
| `--backend <lldb\|gdb>` | Override the `backend` declared in `target(...)`. |
| `--help-ai` | Print the comprehensive AI agent guide in Markdown and exit. |

### Exit Codes

| Code | Meaning |
| --- | --- |
| `0` | Script completed successfully (or `--check` passed). |
| `1` | Script parse, validation, evaluation, or `expect(...)` assertion error. |
| `2` | Debugger adapter, DAP, I/O, timeout, or Ctrl-C infrastructure error. |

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

Note for `gdb` 15+: use fully-qualified Rust function names such as
`breakpoint(function = "simple::compute_score")` because bare function names
can remain pending. `lldb-dap` accepts both bare and qualified names.

Note on variable names: avoid assigning a script variable named `stop`
(use e.g. `hit = wait_break()`), because it shadows the `stop()` builtin in
that script.

### Return Value Types

| Type | Attributes / Methods |
| --- | --- |
| `Stop` | `file` (`str`), `line` (`int`), `function` (`str`) |
| `Frame` | `index` (`int`), `function` (`str`), `file` (`str`), `line` (`int`), `column` (`int`) |
| `ShellResult` | `exit_code` (`int`), `stdout` (`str`), `stderr` (`str`), `duration_ms` (`int`) |
| `Request` | `.wait() -> Response` (waits for the background `curl` call to finish) |
| `Response` | `status` (`int`), `body` (`str`), `duration_ms` (`int`) |

## Text Output Prefix

In default `--format text` mode, `dbac` engine lines (`+++ START`, `+++ STOP`,
`+++ STEP`, `+++ RETURN`, `+++ RESUME`, `+++ LOCALS:`, `+++ ARGS:`, `+++ STACK:`,
`+++ FRAME #...`, `+++ SHELL ...`, `+++ STOP_TARGET ...`, etc.) are prefixed
with `+++ `. Output from Starlark `print(...)` is emitted unprefixed so script
messages stand out cleanly from debugger transcript lines. `--format json` and
`--check` text output are unchanged.

## Secret Masking

Values loaded via `secret_env(name)` are registered in a shared `Redactor` and
replaced with `****` across:

- Text reporter stdout output
- NDJSON reporter stdout output (`--format json`)
- Starlark `print()` output
- Verbose DAP protocol logs on stderr (`--verbose`)
- Error messages emitted by `dbac`

## NDJSON Output Events (`--format json`)

With `--format json`, `dbac` prints one JSON object per line with an `"event"`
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

## Differences from Python

`.dbac` scripts use the Starlark dialect (with top-level `for` and `if`
statements enabled). Key differences from Python:

- No `import` statements.
- No classes or exception handling (`try` / `except` / `raise`).
- No `while` loops (use `for ... in range(...)` or iterate over lists).
- No f-strings - use `+`, `%`, or `"{}".format(...)` instead.
- Use `breakpoint(...)` and `resume()` to control execution instead of Python
  `break` and `continue` statements inside debugger logic.

## Editor Syntax Highlighting

`.dbac` files are valid Starlark (a Python-like syntax). Map `*.dbac` to Python
or Starlark highlighting in your editor:

- **VS Code** (`settings.json`):
  ```json
  {
    "files.associations": {
      "*.dbac": "python"
    }
  }
  ```
  (Use `"starlark"` if you have a Starlark/Bazel extension installed.)
- **Neovim** (`init.lua`):
  ```lua
  vim.filetype.add({
    extension = { dbac = "python" },
  })
  ```
- **Helix** (`languages.toml`):
  ```toml
  [[language]]
  name = "python"
  file-types = ["py", "dbac"]
  ```

## Further Reading

- [docs/ai-guide.md](docs/ai-guide.md) - comprehensive guide and examples for
  AI agents (also printed by `dbac --help-ai`).
- [docs/backend-notes.md](docs/backend-notes.md) - verified `lldb-dap`,
  `gdb -i dap`, return-value extraction, and `starlark` notes.
- [docs/adding-a-language.md](docs/adding-a-language.md) - guide to adding
  new languages or DAP backends (C++, Go, JS/TS).
