# PLAN: dbac (Debug as Code)

A Rust CLI that runs scripted debugging sessions: `dbac ./path/to/script.dbac`.
A script declares the target program, variables (including env-sourced secrets),
breakpoints, inspection steps, and HTTP requests (curl) that trigger the code path.

## Requirements (collected, deduped)

1. Rust CLI, invoked as `dbac <script>`.
2. Script declares the binary/entrypoint to run (+ args, env, cwd).
3. Script variables, with values from literals or environment variables (for secrets/tokens).
4. Actions: set breakpoint (file:line, function), inspect variable, step into / over / out,
   inspect function return value, continue, execute curl request.
5. curl runs concurrently with the debuggee so a request can trigger a breakpoint in a web server.
6. Simple, readable script language that looks like Python.
7. Underlying engine: gdb or lldb.
8. First target language: Rust. Designed for future C++, Go, JS/TS.

## Key design decisions

### Debugger backend: Debug Adapter Protocol (DAP)
Talk to debuggers over DAP (JSON over stdio) instead of scraping CLI output or using gdb/MI.

- `lldb-dap` (installed, LLVM 19) and `gdb -i dap` (installed, gdb 15) both speak DAP.
- Future languages come almost free: Go = `dlv dap`, JS/TS = `vscode-js-debug`, C++ = same as Rust.
- One protocol client, many adapters. A `Backend` enum selects the adapter command line + launch args.
- Return values: gdb DAP exposes a "Return" scope after `stepOut`; lldb-dap exposes a return-value
  variable in locals after step-out. Verified in Phase 0 (spike) before committing to it.

### Script language: Starlark (a Python dialect)
Scripts are written in [Starlark](https://github.com/bazelbuild/starlark), the Python subset used by
Bazel and Buck2, embedded via the `starlark` crate (Meta, Apache-2.0).

Why Starlark instead of a custom Python-like syntax:
- It *is* Python syntax: variables, strings, lists, dicts, functions, `if`, `for`, `print`.
- No custom lexer/parser to write or maintain; syntax errors come with file:line:col for free.
- Sandboxed and deterministic: no file/network/import access except the builtins dbac exposes.
- Simple scripts stay simple (just function calls); loops/ifs are there when needed, not required.

Differences from Python users may notice: no `import`, no classes, no `while`, no f-strings
(use `+`, `%`, or `"{}".format(...)`), no exceptions.

`break` and `continue` are Python keywords, so the API uses `breakpoint()` and `resume()`.

Draft script:

```python
# debug-login.dbac

# --- variables -----------------------------------------------------------
USER = "admin"
PASS = secret_env("API_PASSWORD")                  # required; value masked as **** in all output
BASE = env("BASE_URL", default = "http://localhost:8080")

# --- target --------------------------------------------------------------
target(
    "./target/debug/my-server",
    args = ["--port", "8080"],
    env = {"RUST_LOG": "debug"},
    backend = "lldb",                              # "lldb" | "gdb" (default: "lldb")
    timeout = "30s",                               # default timeout for every wait
)

breakpoint("src/auth.rs:42")
breakpoint(function = "my_server::auth::verify_password")

run()
wait_http(BASE + "/health")                        # poll until the server is up

# Runs in the background so it can hit a breakpoint while the server is paused.
login = curl(["-X", "POST", BASE + "/login", "-u", USER + ":" + PASS,
              "-d", '{"remember": true}'])

stop = wait_break("src/auth.rs:42")                # blocks until this breakpoint is hit
print(stop.function, stop.file, stop.line)

show("username")                                   # prints: username = "admin"
roles = value("user.roles")                        # returns the value as a string
print("roles:", roles)
show_locals()

step_over()
step_into()
ret = step_out()                                   # prints and returns the return value
print("verify_password returned", ret)

resume()

resp = login.wait()                                # wait for the curl to finish
expect(resp.status == 200, "login should succeed")
expect("token" in resp.body)
```

Loops work when useful:

```python
for i in range(3):
    curl(["-X", "POST", BASE + "/login", "-u", USER + ":" + PASS])
    wait_break("src/auth.rs:42")
    show("attempts")
    resume()
```

### Builtins API (v1)

| Builtin | Purpose |
|---|---|
| `env(name, default=None)` | Read env var; error if missing and no default. |
| `secret_env(name)` | Like `env`, but value is registered for masking. |
| `target(program, args=[], env={}, cwd=None, backend="lldb", timeout="30s")` | Declare what to debug. |
| `breakpoint(location=None, function=None)` | `"file:line"` or function name. |
| `run()` | Launch the debuggee. |
| `wait_break(location=None, timeout=None)` | Block until a (specific) breakpoint is hit; returns `Stop`. |
| `wait_http(url, timeout=None)` | Poll URL until it answers. |
| `sleep(duration)` | e.g. `sleep("500ms")`. |
| `show(expr)` / `value(expr)` | Print `expr = value` / return value as string. |
| `show_locals()` | Print all locals in current frame. |
| `step_over()` / `step_into()` / `step_out()` | Step; `step_out` returns the function's return value. |
| `last_return()` | Last captured return value. |
| `resume()` | Continue execution. |
| `curl(args)` | Spawn `curl` in background; returns `Request` with `.wait()` -> `Response(status, body, duration_ms)`. |
| `expect(cond, message="")` | Assertion; failure ends the run with exit code 1. |

### curl execution
Shell out to the system `curl` binary (no HTTP client re-implementation). Args are a list, so secrets
with spaces or quotes are passed safely without shell parsing. Each call runs in the background;
pending requests are collected (or killed) at session end.

### Output
Human-readable transcript by default; `--format json` for CI. Secret values are masked as `****`
everywhere (stdout, `print`, DAP logs, curl echo). Exit code: 0 success, 1 script/assertion failure,
2 debugger/infra error.

## Proposed crate layout

```
Cargo.toml
src/
  main.rs                 CLI entry (clap)
  cli.rs                  arg parsing
  script/                 Starlark host: load/eval script, register builtins
    builtins/             one file per builtin group (target, breakpoints, inspect, step, curl, expect, env)
    values/               Starlark value types exposed to scripts (Stop, Request, Response)
  vars/                   env resolution, secret registry, redactor
  dap/                    DAP client: transport, messages, request/response/event loop
  backend/                Backend enum + per-adapter launch config (lldb.rs, gdb.rs)
  engine/                 debug session state driven by builtins
  http/                   curl runner (background process, result collection)
  report/                 text + json reporters
tests/
  fixtures/               small Rust programs (cli + axum web server) to debug
  *_test.rs
scripts/
  build.sh  test.sh  fixtures-build.sh  lint.sh
```

---

### Phase 0: Spike - validate DAP backends and Starlark embedding [STATUS: DONE]
- Goal: prove both debuggers can do every required action on a Rust binary, and Starlark can host blocking builtins.
- Tasks:
  - [x] Write a tiny Rust fixture (function with args, struct, return value) under `tests/fixtures/simple`.
  - [x] Hand-drive `lldb-dap` and `gdb -i dap` with a throwaway script: launch, setBreakpoints, stopped event, stackTrace, scopes, variables, evaluate, next, stepIn, stepOut, continue.
  - [x] Confirm how each exposes return value after `stepOut`; record exact field/scope names.
  - [x] Confirm Rust pretty-printing (String, Vec, Option, struct fields) in both.
  - [x] Throwaway Starlark host: register one native function holding mutable Rust state, call it from a script, return a custom value with attributes.
  - [x] Write findings to `docs/backend-notes.md`.
- Done when: notes document a working DAP message sequence per backend (incl. return value or a fallback) and a working Starlark host pattern.

### Phase 1: Project skeleton + CLI [STATUS: DONE]
- Goal: `dbac <script>` builds, parses args, reads the file, exits cleanly.
- Tasks:
  - [x] `cargo init --name dbac`; add `clap`, `anyhow`/`thiserror`, `serde`, `serde_json`, `starlark`.
  - [x] CLI flags: `<script>`, `--format text|json`, `--verbose` (dump DAP traffic), `--backend` override.
  - [x] `scripts/build.sh`, `scripts/test.sh`, `scripts/lint.sh` (fmt + clippy).
  - [x] Baseline tests: `dbac --help` and missing-file error.
- Done when: `scripts/build.sh` and `scripts/test.sh` pass; `dbac missing.dbac` exits 2 with a clear message.

### Phase 2: Starlark host + script validation [STATUS: DONE]
- Goal: load and evaluate scripts with the full builtin API stubbed, so syntax and API usage can be checked without a debugger.
- Tasks:
  - [x] Starlark globals with every v1 builtin registered (signatures + keyword args), backed by a recording stub.
  - [x] Enums for closed sets: `BackendKind` (Lldb, Gdb), `StepKind` (Over, Into, Out), `BreakLocation` (FileLine, Function).
  - [x] Argument validation: `"file:line"` format, duration strings, unknown backend -> clear error with script line.
  - [x] `dbac --check script.dbac`: parse + evaluate against stubs, report the planned actions.
  - [x] Tests: valid script records expected action list; syntax error and bad-argument cases.
- Done when: tests pass; `--check` prints the action plan for the example script.

### Phase 3: Env vars, secrets, masking [STATUS: DONE]
- Goal: `env` / `secret_env` work and secrets never leak.
- Tasks:
  - [x] `env(name, default)` and `secret_env(name)`; missing var error names the variable and script line.
  - [x] Secret registry + `Redactor` applied to every output path (print, show, reporter, verbose logs).
  - [x] Unit tests: defaults, missing var, masking inside concatenated strings (`USER + ":" + PASS`).
- Done when: tests pass; a script that prints a secret shows `****`.

### Phase 4: DAP client core [STATUS: DONE]
- Goal: a typed, backend-agnostic DAP client over stdio.
- Tasks:
  - [x] Transport: `Content-Length` framing, reader thread, request seq correlation.
  - [x] Typed requests/responses/events used by v1 only: initialize, launch, setBreakpoints, setFunctionBreakpoints, configurationDone, threads, stackTrace, scopes, variables, evaluate, next, stepIn, stepOut, continue, disconnect; events stopped, output, exited, terminated.
  - [x] Event queue with timeout-based `wait_for_stopped`.
  - [x] `--verbose` logs raw DAP traffic (with redaction).
  - [x] Unit tests with an in-memory fake adapter.
- Done when: fake-adapter tests pass for request/response correlation, events, and timeouts.

### Phase 5: lldb backend + debugger builtins [STATUS: TODO]
- Goal: run a script end-to-end against a CLI Rust fixture using lldb-dap.
- Tasks:
  - [ ] `Backend::Lldb` launch config (program, args, env, cwd, Rust formatters via `rust-lldb` init commands).
  - [ ] Replace stubs with real implementations: `target`, `run`, `breakpoint`, `wait_break`, `show`, `value`, `show_locals`, `step_*`, `last_return`, `resume`.
  - [ ] `Stop` value type (`function`, `file`, `line`); `step_out` returns the return value.
  - [ ] Text reporter: location (`file:line fn`), values, step results.
  - [ ] `scripts/fixtures-build.sh`; integration test runs `tests/fixtures/simple/debug.dbac` and asserts transcript.
- Done when: integration test passes locally with lldb-dap; all prior tests still green.

### Phase 6: curl execution + web server flow [STATUS: TODO]
- Goal: trigger breakpoints in a running web server via scripted curl.
- Tasks:
  - [ ] Background curl runner (spawn `curl` with list args, capture status via `-w`, body, duration).
  - [ ] `Request` value with `.wait()`; `Response` value with `status`, `body`, `duration_ms`.
  - [ ] `wait_http(url)` readiness poll; `sleep(duration)`; `expect(cond, message)`.
  - [ ] Ensure curl is not blocked by a stopped debuggee: engine keeps processing DAP events while curl runs.
  - [ ] Fixture: small axum server with an auth handler; integration test: curl with `secret_env` password hits breakpoint, inspects args, resumes, expects 200.
- Done when: web-server integration test passes; secret password never appears in output.

### Phase 7: gdb backend [STATUS: TODO]
- Goal: same scripts run with `backend = "gdb"`.
- Tasks:
  - [ ] `Backend::Gdb` launch config (`gdb -i dap`, Rust pretty-printers via `rust-gdb` setup).
  - [ ] Map return-value retrieval to gdb's "Return" scope.
  - [ ] Run existing integration tests parameterized over both backends.
- Done when: all integration tests pass on lldb and gdb.

### Phase 8: Reporting and robustness [STATUS: TODO]
- Goal: CI-friendly output and reliable failure modes.
- Tasks:
  - [ ] `--format json` reporter (one event per action).
  - [ ] Timeouts on every wait; on failure dump stack trace + locals, then clean shutdown (disconnect + kill debuggee + kill pending curl).
  - [ ] Map Starlark errors and `expect` failures to exit code 1 with script line; infra errors to 2; Ctrl-C cleanup.
- Done when: tests cover timeout, assertion failure, debuggee crash, and json output schema.

### Phase 9: Docs + examples [STATUS: TODO]
- Goal: users can write scripts without reading source.
- Tasks:
  - [ ] `README.md`: install, quickstart, full builtin reference, "differences from Python" section.
  - [ ] `examples/`: CLI app, web API login with env token, loop example.
  - [ ] Editor tip: map `*.dbac` to Python/Starlark syntax highlighting.
  - [ ] `docs/adding-a-language.md`: how to add a backend (Go/dlv, JS/js-debug, C++).
- Done when: every example runs successfully via `scripts/test.sh`.

### Phase 10 (future): Additional languages [STATUS: TODO]
- Goal: Go, JS/TS, C++ support via their DAP adapters.
- Tasks:
  - [ ] C++: reuse lldb/gdb backends; add fixture + tests.
  - [ ] Go: `Backend::Delve` (`dlv dap`); verify return values (`dlv` exposes them after step-out).
  - [ ] JS/TS: `Backend::JsDebug` (vscode-js-debug, `pwa-node`); source maps for TS.
  - [ ] `target()` auto-detects backend by file type where unambiguous.
- Done when: each language has a passing example script.

---

## Unknowns, risks, assumptions

- Assumption: Starlark over a hand-written Python-like parser. Real Python syntax, no parser to maintain, sandboxed. Alternative if you want *full* Python (imports, classes, f-strings): embed RustPython or PyO3, at the cost of size, sandboxing, and a Python runtime dependency.
- Risk: `starlark` crate API changes between versions; pin the version.
- Assumption: DAP over direct gdb/lldb CLI. Fallback if a DAP gap blocks Rust: gdb/MI (`-exec-finish` returns the value reliably).
- Risk: return-value support differs per adapter/version (lldb-dap 19, gdb 15). Phase 0 confirms it.
- Risk: Rust pretty-printing in lldb-dap needs rust-lldb's formatters loaded via init commands.
- Risk: inlined/optimized code breaks stepping and variables; assume debug builds (`cargo build`, no `--release`).
- Assumption: `curl` binary is available on PATH; we shell out instead of embedding an HTTP client.
- Assumption: single-threaded stop handling (stop all threads on hit); multi-thread selection deferred.
- Open: file extension (`.dbac` vs `.star`) and builtin names (`show`, `value`, `resume`, `wait_break`) are drafts - adjust before Phase 2.
