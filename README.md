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
  return_value/    # Minimal primitive and struct return-value capture
    dbacs/primitive_return.dbac
    dbacs/struct_return.dbac
    debug.sh
  web_server/      # Axum server triggered with background curl requests
    dbacs/web_login.dbac
    dbacs/web_loop.dbac
    debug.sh
```

Run via each example's `debug.sh` helper:

```sh
# CLI debugging example (lldb-dap by default)
./examples/cli_simple/debug.sh
./examples/cli_simple/debug.sh --backend gdb

# Minimal return-value examples (primitive and struct)
./examples/return_value/debug.sh
./examples/return_value/debug.sh struct_return
./examples/return_value/debug.sh struct_return --backend gdb

# Web server login and loop examples (defaults API_PASSWORD=demo-secret)
./examples/web_server/debug.sh
./examples/web_server/debug.sh web_loop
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

### Exit Codes

| Code | Meaning |
| --- | --- |
| `0` | Script completed successfully (or `--check` passed). |
| `1` | Script parse, validation, evaluation, or `expect(...)` assertion error. |
| `2` | Debugger adapter, DAP, I/O, timeout, or Ctrl-C infrastructure error. |

## Builtin Reference

All relative paths in `target(...)` (`program`, `cwd`) and
`breakpoint("file:line")` resolve relative to the directory containing the
`.dbac` script. Durations accept positive integers with `ms`, `s`, or `m`
suffixes (for example `"500ms"`, `"15s"`, `"2m"`).

| Builtin | Returns | Description |
| --- | --- | --- |
| `env(name, default = None)` | `str` | Read environment variable `name`, or `default` if unset. Fails in live mode if unset and no default is given. |
| `secret_env(name)` | `str` | Read required secret environment variable `name` and register it for redaction as `****`. |
| `target(program, args = [], env = {}, cwd = None, backend = "lldb", timeout = "30s")` | `None` | Configure the debuggee binary, arguments, environment, working directory, backend (`"lldb"` or `"gdb"`), and default timeout. |
| `breakpoint(location = None, function = None)` | `None` | Register a breakpoint by `location = "file:line"` (positional or keyword) or `function = "name"`. Pass exactly one. |
| `run()` | `None` | Spawn the debugger adapter, launch the target, register breakpoints, and start execution. |
| `wait_break(location = None, timeout = None)` | `Stop` | Wait for the next breakpoint stop (optionally matching a `"file:line"` location and overriding timeout). |
| `wait_http(url, timeout = None)` | `None` | Poll `url` with `curl` until it succeeds or the timeout expires. |
| `sleep(duration)` | `None` | Pause script execution for `duration` (e.g. `"250ms"`, `"2s"`). |
| `show(expr)` | `None` | Evaluate `expr` in the current frame and emit it to the reporter. |
| `value(expr)` | `str` | Evaluate `expr` in the current frame and return its formatted value as a string. |
| `show_locals()` | `None` | Emit variables from the backend's local scopes (`Locals` on `lldb`, `Arguments`/`Locals` on `gdb`). |
| `step_over()` | `None` | Step over the current line and emit the new stop location. |
| `step_into()` | `None` | Step into the call on the current line and emit the new stop location. |
| `step_out()` | `str` | Step out of the current frame, emit and return the captured return value (empty string if unavailable). |
| `last_return()` | `str` | Return the return value captured by the most recent `step_out()` (empty string if none). |
| `resume()` | `None` | Continue target execution after a stop. |
| `curl(args)` | `Request` | Spawn `curl` asynchronously with the non-empty argument list `args`. |
| `expect(cond, message = "")` | `None` | Assert `cond` is true. Fails with exit code `1` and script location in live mode if false. |

Note for `gdb` 15+: use fully-qualified Rust function names such as
`breakpoint(function = "simple::compute_score")` because bare function names
can remain pending. `lldb-dap` accepts both bare and qualified names.

### Return Value Types

| Type | Attributes / Methods |
| --- | --- |
| `Stop` | `file` (`str`), `line` (`int`), `function` (`str`) |
| `Request` | `.wait() -> Response` (waits for the background `curl` call to finish) |
| `Response` | `status` (`int`), `body` (`str`), `duration_ms` (`int`) |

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

- [docs/backend-notes.md](docs/backend-notes.md) - verified `lldb-dap`,
  `gdb -i dap`, return-value extraction, and `starlark` notes.
- [docs/adding-a-language.md](docs/adding-a-language.md) - guide to adding
  new languages or DAP backends (C++, Go, JS/TS).
