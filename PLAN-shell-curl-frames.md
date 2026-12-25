# Plan: String Return Fix, `+++` Log Prefix, Shell Execution, Structured `curl`, and Stack Frames

Fix extra trailing ` {` on LLDB `String` return values, prefix `dbac` engine log
lines with `+++ `, add synchronous `shell(...)` execution, redesign `curl(...)`
to structured keyword arguments, and add stack frame inspection, selection, and
frame-scoped locals/args inspection.

## Confirmed Requirements

- **Fix LLDB string return value**: Strip the trailing child-block opener ` {`
  (and handle multi-line `thread info` return blocks) so `step_out()` returns
  `"Hello, abc!"` cleanly on both LLDB and GDB.
- **`+++ ` log prefix**: Prefix `dbac` engine log lines in `TextReporter` only
  (`+++ START`, `+++ STOP`, `+++ STEP`, `+++ RETURN`, `+++ RESUME`, `+++ LOCALS:`,
  `+++ STACK:`, `+++ STOP_TARGET`, etc.). Keep script `print(...)` output
  unprefixed, and leave `--format json` and `--check` text output unchanged.
- **Shell command execution**: Synchronous
  `shell(cmd, cwd = None, env = {}, timeout_ms = None, check = True) -> ShellResult`
  exposing `.exit_code`, `.stdout`, `.stderr`, and `.duration_ms`; fails with
  exit code `1` on non-zero exit unless `check = False`.
- **Structured `curl(...)`**: Breaking replacement of `curl([...])` with
  `curl(url, method = "GET", headers = {}, body_json = None, body_text = None, files = None, auth = None)`
  returning an async `Request` handle (with `.wait() -> Response`).
  - `body_json`, `body_text`, and `files` are mutually exclusive.
  - `files` entries without `=` map to `-F "file<N>=@<path>"` (1-indexed,
    matching `file1=@/path/to/a.jpg`); entries containing `=` pass through as
    `-F <entry>` with relative paths after `=@` resolved against script dir.
  - Optional `auth = "user:pass"` maps to `-u` for HTTP Basic Auth.
- **Stack frame support**:
  - Inspecting the current stack (`stack(limit = None)`, `show_stack(limit = None)`).
  - Selecting a frame (`select_frame(index_or_frame)`).
  - Inspecting locals, arguments, and expressions in the selected frame
    (`show()`, `value()`, `show_locals()`, `locals()`, `args()`, `show_args()`).
  - Setting breakpoints by frame is explicitly deferred to a later plan.
- **Constraints** (per `AGENTS.md`): Rust 2024 edition, one `struct`/`enum` per
  file, sparse `mod.rs`, `thiserror` in library modules, zero `unsafe`, `tracing`
  for debug logs, tests in separate `_test.rs` / `tests/` files, validated via
  `./scripts/lint.sh` and `./scripts/test.sh` (`cargo nextest run --test-threads 1 --fail-fast`
  and `cargo test --doc`).

## Observed Facts (Pre-Planning Probe)

- `lldb-dap` (LLVM 19.1.1) on `examples/rust_string`: `evaluate("thread info", context: "repl")`
  returns a multi-line block for `alloc::string::String`:
  `Return value: (alloc::string::String) $0 = "Hello, abc!" {\n  vec = size=11 {\n    ...\n  }\n}`.
  `parse_thread_info_return_value` in `src/backend/lldb_adapter.rs` reads only
  the first line, leaving the trailing ` {`.
- `gdb -i dap` (GNU 15.1) returns `"(return)"` in `Locals` with `"\"Hello, abc!\""`
  (no trailing `{`).
- `gdb -i dap` exposes separate `"Arguments"` and `"Locals"` scopes; `lldb-dap`
  19.1.1 exposes a single `"Locals"` scope containing both arguments and locals.

---

### Phase 1: Fix Extra ` {` in LLDB String Return Values [STATUS: DONE]
- Goal: Parse LLDB `thread info` summary+child blocks cleanly so `step_out()` returns `"Hello, abc!"` without a trailing ` {`, and lock it in with unit and dual-backend integration tests.
- Tasks:
  - [x] Update `parse_thread_info_return_value` in `src/backend/lldb_adapter.rs` to strip an unbalanced trailing ` {` when preceded by a non-empty summary (e.g. `"Hello, abc!" {`, `Some("x") {`, `size=3 {`), collapse brace-only multi-line struct dumps (`$0 = {\n  a = 1\n}`) into a single line, and preserve existing single-line values (`35`, `{label:"score:42", total:42}`).
  - [x] Add unit tests in `src/backend/lldb_adapter_test.rs` covering `alloc::string::String` summary + child block, `Option`/`Vec` summary + child block, multi-line struct without summary, and single-line scalar/struct values.
  - [x] Add `examples/rust_string` to `scripts/fixtures-build.sh` and add `--check` plus live `--backend lldb` and `--backend gdb` regression tests in `tests/examples_test.rs` asserting `"Hello, abc!"` with no trailing `{`.
- Done when: `./scripts/fixtures-build.sh && ./scripts/lint.sh && ./scripts/test.sh` pass, and `./examples/rust_string/debug.sh` and `./examples/rust_string/debug.sh --backend gdb` both print `RETURN "Hello, abc!"` and `my_string_fn out: "Hello, abc!"` without `{`.

### Phase 2: Prefix `dbac` Text Log Lines with `+++ ` [STATUS: DONE]
- Goal: Prefix all `dbac` engine lines in `TextReporter` with `+++ ` while leaving script `print()` lines unprefixed and `--format json` / `--check` unchanged.
- Tasks:
  - [x] In `src/report/text_reporter.rs`, add `const LOG_PREFIX: &str = "+++ ";` and an internal `emit_log(&mut self, line: &str)` helper that applies secret redaction and prefixes `+++ `, keeping raw `emit` for `on_print`.
  - [x] Route all engine `Reporter` methods on `TextReporter` (`on_target_start`, `on_target_stop`, `on_stop`, `on_show`, `on_locals`, `on_step`, `on_return_value`, `on_resume`, `on_info`, `on_error`, `on_stack_trace`, including indented child lines) through `emit_log`, leaving `on_print` unprefixed.
  - [x] Update `src/report/text_reporter_test.rs` to assert `+++ ` on every engine event line and no prefix on `on_print`, and verify `src/report/json_reporter_test.rs` remains unchanged.
  - [x] Update or add assertions in `tests/examples_test.rs`, `tests/lldb_test.rs`, `tests/gdb_test.rs`, `tests/lifecycle_test.rs`, and `tests/robustness_test.rs` confirming `+++ `-prefixed engine lines alongside unprefixed script `print()` output.
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass, and running `./examples/rust_string/debug.sh` outputs `+++ START`, `+++ STOP`, `+++ STEP out ->`, `+++ RETURN`, unprefixed `my_string_fn out: ...`, `+++ RESUME`, and `+++ STOP_TARGET graceful`.

### Phase 3: Shell Command Runner, Engine Wiring, and Reporting [STATUS: DONE]
- Goal: Build an interruptible, timeout-bounded, secret-safe shell execution module (`src/shell/`) and wire `DebugSession::run_shell(...)` with text and JSON reporting.
- Tasks:
  - [x] Create `src/shell/` (one type per file, sparse `mod.rs`) and register `pub mod shell;` in `src/lib.rs`:
    - `src/shell/error.rs`: `ShellError` (`thiserror`) with `Io`, `Timeout`, `Interrupted`, `NonZeroExit { exit_code, stderr }`, and `ChildError`.
    - `src/shell/shell_options.rs`: `ShellOptions` (`cwd`, `env`, `timeout`).
    - `src/shell/shell_result.rs`: `ShellResult` (`exit_code`, `stdout`, `stderr`, `duration_ms`).
    - `src/shell/runner.rs`: `run_shell_command(cmd, options, interrupted)` invoking `sh -c <cmd>` with piped stdout/stderr drained on background threads, `try_wait` polling with timeout and Ctrl-C kill/reap, and zero `unsafe`.
    - `src/shell/runner_test.rs`: unit tests for stdout/stderr capture, non-zero exit code, `cwd`, `env`, timeout kill, and interrupt flag cancellation.
  - [x] Extend `Reporter` (`src/report/reporter.rs`), `ReportEvent` (`src/report/report_event.rs`), `TextReporter`, and `JsonReporter` with shell execution reporting (`+++ SHELL <cmd>` / `+++ SHELL exit=<code> duration_ms=<ms>` in text; redacted `ReportEvent::Shell` in JSON).
  - [x] Add `EngineError::Shell(#[from] ShellError)` in `src/engine/error.rs` and `DebugSession::run_shell(&mut self, cmd, cwd, env, timeout_override, check)` in `src/engine/debug_session.rs` (resolving relative `cwd` against `self.script_dir`, defaulting timeout to `self.timeout`, redacting secrets in logs/errors, and returning `ShellError::NonZeroExit` when `check && exit_code != 0`).
  - [x] Update `is_infra_error` in `src/script/script_host.rs` so `ShellError::NonZeroExit` maps to exit code `1` (script error) while `Io`/`Timeout`/`Interrupted`/`ChildError` map to exit code `2` (infra error).
  - [x] Add unit tests in `src/report/text_reporter_test.rs`, `src/report/json_reporter_test.rs`, and `src/engine/debug_session_test.rs`.
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass with all `src/shell/`, reporter, and engine unit tests green.

### Phase 4: Starlark `shell(...)` Builtin and End-to-End Tests [STATUS: TODO]
- Goal: Expose `shell(cmd, cwd = None, env = {}, timeout_ms = None, check = True) -> ShellResult` to `.dbac` scripts with check-mode validation and live integration tests.
- Tasks:
  - [ ] Add `ShellResultValue` in `src/script/values/shell_result_value.rs` (re-exported from `src/script/values/mod.rs`) exposing `.exit_code` (`int`), `.stdout` (`str`), `.stderr` (`str`), `.duration_ms` (`int`), and `ShellResultValue::stub()`.
  - [ ] Add `RecordedAction::Shell` variant and `Display` formatting in `src/script/recorded_action.rs`.
  - [ ] Add `src/script/builtins/shell_builtins.rs` implementing `shell(cmd, cwd = None, env = {}, timeout_ms = None, check = True)` with validation (non-empty `cmd`, non-empty `cwd` when set, positive `timeout_ms` when set), check-mode stubbing, and live delegation to `DebugSession::run_shell`; register in `src/script/builtins/mod.rs` and `src/script/evaluate.rs`.
  - [ ] Add check-mode tests in `tests/script_test.rs` covering defaults, all kwargs, stub attributes, and validation errors.
  - [ ] Add integration test suite `tests/shell_test.rs` verifying stdout/stderr/exit_code/duration_ms, relative `cwd`, custom `env`, `check = True` exit code `1` vs `check = False` non-zero return, `timeout_ms` exit code `2`, `--format json` `shell` event, and `secret_env(...)` redaction across stdout/stderr/JSON.
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass with all new `shell(...)` check-mode and live integration tests green.

### Phase 5: Redesigned Structured `curl(...)` Builtin [STATUS: TODO]
- Goal: Replace list-based `curl([...])` with structured `curl(url, method = "GET", headers = {}, body_json = None, body_text = None, files = None, auth = None)` returning an async `Request` handle, and migrate all in-repo scripts and tests.
- Tasks:
  - [ ] Add `CurlRequest` (and body enum, one type per file) in `src/http/curl_request.rs` and `src/http/curl_body.rs` (re-exported in `src/http/mod.rs`) with `to_curl_args(&self, script_dir: &Path) -> Vec<String>`:
    - `-X <method>` (default `"GET"`), `-H "<k>: <v>"` for each header, optional `-u <auth>`.
    - `CurlBody::Json(String)`: auto-add `-H "Content-Type: application/json"` unless a `Content-Type` header (case-insensitive) is already present, plus `--data-raw <json>`.
    - `CurlBody::Text(String)`: `--data-raw <text>` (literal, safe for leading `@`).
    - `CurlBody::Files(Vec<String>)`: bare path entries map to `-F "file<N>=@<resolved_path>"` (1-indexed); entries containing `=` resolve the path after `=@` against `script_dir` (preserving optional curl `;type=` / `;filename=` suffixes) and pass `-F <entry>`.
    - Append `url` as the target argument.
  - [ ] Add unit tests in `src/http/curl_request_test.rs` covering default GET, headers, JSON auto Content-Type and override, literal text with leading `@`, bare + named `files` path resolution, and `auth`.
  - [ ] Update `DebugSession::spawn_curl` in `src/engine/debug_session.rs` to accept `&CurlRequest`, resolve args against `self.script_dir`, and emit redacted `+++ CURL ...` log lines.
  - [ ] Update `src/script/builtins/http_builtins.rs` and `RecordedAction::Curl` in `src/script/recorded_action.rs`:
    - Expose `curl(url, method = "GET", headers = {}, body_json = None, body_text = None, files = None, auth = None) -> Request`.
    - Serialize Starlark `body_json` values to JSON strings (rejecting non-JSON-serializable values clearly).
    - Enforce validation: non-empty `url`/`method`/`auth`, non-empty `files` list, no CR/LF in header names/values, and mutual exclusivity across `body_json`, `body_text`, and `files`.
  - [ ] Migrate all existing `curl([...])` calls in `examples/web_server/dbacs/*.dbac`, `tests/script_test.rs`, `tests/vars_test.rs`, `tests/web_test.rs`, `tests/lifecycle_test.rs`, `tests/robustness_test.rs`, and `src/report/json_reporter_test.rs` to the new structured signature.
  - [ ] Add integration tests in `tests/curl_test.rs` (against an in-process local `TcpListener` HTTP echo server) verifying `method`, `headers`, `body_json`, `body_text`, multipart `files` (bare and `name=@path`), `auth` with `secret_env` redaction, mutual-exclusivity errors, and rejection of legacy list-arg `curl([...])`.
- Done when: `./scripts/fixtures-build.sh && ./scripts/lint.sh && ./scripts/test.sh` pass with all migrated examples/tests and new structured `curl(...)` tests green.

### Phase 6: Stack Frame Engine, Backend Hooks, and Reporting [STATUS: DONE]
- Goal: Support fetching stack frames, selecting an active frame, and querying frame-scoped expressions, locals, and arguments in `DebugSession`, backends, and reporters.
- Tasks:
  - [x] Probe `lldb-dap` 19.1.1 and `gdb -i dap` 15.1 on a multi-frame stop (`examples/cli_simple` stopped in `compute_score` called by `verify_user`) to verify caller-frame `scopes`/`variables`/`evaluate` and how LLDB isolates arguments from locals (e.g. `frame variable --no-locals` vs `Locals` scope); record verified findings for `docs/backend-notes.md`.
  - [x] Add `FrameInfo` (`index`, `frame_id`, `file`, `line`, `column`, `function`) in `src/engine/frame_info.rs` and re-export in `src/engine/mod.rs`.
  - [x] Add argument extraction hook on `BackendAdapter` (`src/backend/backend_adapter.rs`) and implement in `src/backend/gdb_adapter.rs` (via `"Arguments"` scope) and `src/backend/lldb_adapter.rs` (using the verified Phase 6 probe approach), plus unit tests in `lldb_adapter_test.rs` and `gdb_adapter_test.rs`.
  - [x] Track `selected_frame: Option<FrameInfo>` on `DebugSession` (`src/engine/debug_session.rs`), resetting it on every stop/step/resume/shutdown, and route `evaluate_expr` (`show`, `value`) and `show_locals` through `active_frame_id()`.
  - [x] Add `DebugSession` methods `stack(limit)`, `show_stack(limit)`, `select_frame(index)`, `locals()`, `args()`, and `show_args()`, plus `EngineError::InvalidFrameIndex { index, total }` in `src/engine/error.rs` (mapped to script exit code `1`).
  - [x] Extend `Reporter`, `ReportEvent`, `TextReporter`, and `JsonReporter` with `on_frame_select` (`+++ FRAME #<index> <file>:<line> <function>` / `{"event": "frame", ...}`) and `on_args` (`+++ ARGS:` / `{"event": "args", "variables": [...]}`), and add unit tests in `text_reporter_test.rs`, `json_reporter_test.rs`, and `debug_session_test.rs`.
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass with all backend, engine, and reporter stack-frame unit tests green.

### Phase 7: Stack Frame Starlark Builtins and Live Dual-Backend Tests [STATUS: TODO]
- Goal: Expose `Frame`, `stack()`, `show_stack()`, `select_frame()`, `locals()`, `args()`, and `show_args()` in Starlark and verify caller-frame inspection end-to-end on both LLDB and GDB.
- Tasks:
  - [ ] Add `FrameValue` in `src/script/values/frame_value.rs` (re-exported in `src/script/values/mod.rs`) exposing `.index` (`int`), `.function` (`str`), `.file` (`str`), `.line` (`int`), and `.column` (`int`).
  - [ ] Add `RecordedAction` variants (`Stack`, `ShowStack`, `SelectFrame`, `Locals`, `Args`, `ShowArgs`) in `src/script/recorded_action.rs`.
  - [ ] Add `src/script/builtins/frame_builtins.rs` (registered in `src/script/builtins/mod.rs` and `src/script/evaluate.rs`):
    - `stack(limit = None) -> list[Frame]` (validates positive `limit` when set; returns a deterministic stub frame list in check mode).
    - `show_stack(limit = None) -> None`.
    - `select_frame(frame) -> Frame` (accepts non-negative `int` index or a `Frame` value; rejects negative ints and other types).
    - `locals() -> dict[str, str]`, `args() -> dict[str, str]`, and `show_args() -> None` (all operating on the currently selected frame; returning stub `{}` in check mode).
  - [ ] Add check-mode tests in `tests/script_test.rs` covering all stack-frame builtins, `Frame` stub attributes, `select_frame` with both `int` and `Frame`, and invalid arguments.
  - [ ] Add live integration test suite `tests/stack_frame_test.rs` running on both `--backend lldb` and `--backend gdb` against `examples/cli_simple` (stopped in `compute_score`):
    - Verify `stack()` order (`compute_score` -> `verify_user` -> `main`) and `show_stack()` output.
    - Select caller frame `1` (`verify_user`) by index and by `Frame` object; verify `show()`, `value()`, `show_locals()`, `locals()`, `args()`, and `show_args()` inspect `verify_user` rather than `compute_score`.
    - Switch back to frame `0` (`compute_score`) and verify its args/locals; step out and confirm selected frame resets to frame `0`.
    - Verify out-of-range `select_frame(999)` exits with code `1` and `--format json` emits `stack_trace`, `frame`, `locals`, and `args` events.
- Done when: `./scripts/fixtures-build.sh && ./scripts/lint.sh && ./scripts/test.sh` pass with all stack-frame tests green on both LLDB and GDB.

### Phase 8: Examples, Documentation, and End-to-End Verification [STATUS: TODO]
- Goal: Add example coverage for stack frames and shell execution, update user and AI documentation, and verify all examples end-to-end.
- Tasks:
  - [ ] Add `examples/cli_simple/dbacs/stack_frames.dbac` demonstrating `stack()`, `show_stack()`, `select_frame(...)`, `locals()`, `args()`, `show(...)` in a caller frame, and `shell(...)`, and add it to `tests/examples_test.rs`.
  - [ ] Update `README.md` and `docs/ai-guide.md` (which backs `dbac --help-ai`):
    - Document `+++ ` text log prefix vs unprefixed script `print()`.
    - Document `shell(...)` and `ShellResult`, structured `curl(...)`, and `stack()`/`show_stack()`/`select_frame()`/`locals()`/`args()`/`show_args()`/`Frame`.
    - Update the NDJSON Output Events table with `shell`, `frame`, and `args`, and list `examples/rust_string` and `stack_frames.dbac` in Quickstart.
  - [ ] Update `docs/backend-notes.md` with verified LLDB `thread info` multi-line return value notes and LLDB vs GDB caller-frame `scopes`/`args` findings.
- Done when: `./scripts/build.sh && ./scripts/fixtures-build.sh && ./scripts/lint.sh && ./scripts/test.sh` pass, and smoke-running `./examples/rust_string/debug.sh`, `./examples/cli_simple/debug.sh`, `./examples/cli_simple/debug.sh stack_frames`, `./examples/return_value/debug.sh`, and `./examples/web_server/debug.sh` all succeed cleanly.

---

## Unknowns, risks, assumptions

- **LLDB `args()` vs `locals()` separation**: `gdb -i dap` exposes distinct `"Arguments"` and `"Locals"` scopes, whereas `lldb-dap` 19.1.1 merges both into `"Locals"`. Phase 6 probes `lldb-dap` on a caller frame first (for example `evaluate("frame variable --no-locals", Some(frame_id), "repl")` vs scope filtering) so LLDB `args()` behavior is verified before locking in the adapter code.
- **Starlark `body_json` conversion**: Assumes `starlark 0.14.3` `Value::to_json()` (or manual `serde_json::Value` walk if needed) handles nested dicts, lists, strings, ints, floats, bools, and `None`, rejecting non-JSON Starlark objects cleanly in check and live mode.
- **Breaking `curl(...)` API change**: Replacing `curl([...])` with structured kwargs breaks any external `.dbac` scripts written against the list API; all in-repo examples, tests, and docs migrate in Phases 5 and 8.
- **Shell portability**: `shell(...)` runs via `sh -c <cmd>`, assuming a Unix/Linux/macOS environment (matching `lldb-dap` and `gdb`). Windows shell support is out of scope.
- **Deferred scope**: Setting breakpoints by frame (and live breakpoint mutation while a session is running) is intentionally excluded from this plan per user decision and can be planned separately later.
