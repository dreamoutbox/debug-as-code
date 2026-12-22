# Plan: Start and Stop Binary Run (`start()` / `stop(kill=...)`)

Add explicit debuggee lifecycle control to `.dbac` scripts: replace `run()` with
`start()`, add `stop(kill = False, timeout = None)` supporting graceful stop
(with timeout fallback to force-kill) and immediate force-kill, and allow
stopping and restarting targets within a single script.

## Confirmed Requirements

- **Scope**: Debugged target lifecycle (start/stop the `target(...)` binary
  under the debugger, supporting stop and restart within one script).
- **Builtin API**:
  - Replace `run()` with `start()` (breaking change; update existing scripts,
    examples, tests, and docs).
  - Add `stop(kill = False, timeout = None)`:
    - `kill = False` (default): attempt graceful stop (`SIGTERM` / DAP
      `terminate`) and wait up to `timeout` (default `5s`); if the debuggee
      does not exit in time, escalate to force-kill (`SIGKILL` + disconnect).
    - `kill = True`: skip graceful wait and force-kill immediately (`SIGKILL`
      + bounded `disconnect(terminateDebuggee = true)` + reap adapter).
- **Restartability**: After `stop(...)`, `DebugSession` clears live adapter
  state while preserving `target` and `breakpoints` so `start()` can be called
  again immediately (or after re-configuring `target(...)` / `breakpoint(...)`).
- **Constraints** (per `AGENTS.md`): Rust 2024 edition, one `struct`/`enum` per
  file, sparse `mod.rs`, `thiserror` in library crates, zero `unsafe` (use
  safe OS `kill` command for Unix signaling), `tracing` for debug logs, tests
  via `./scripts/lint.sh` and `./scripts/test.sh` (`cargo nextest run
  --test-threads 1 --fail-fast` and `cargo test --doc`).

## Observed Adapter Facts (Pre-Planning Probe)

- `lldb-dap` (LLVM 19.1.1): advertises `supportTerminateDebuggee: true`, does
  **not** advertise `supportsTerminateRequest`, emits `process` event with
  `systemProcessId`.
- `gdb -i dap` (GNU 15.1): advertises both `supportsTerminateRequest: true` and
  `supportTerminateDebuggee: true`.

---

### Phase 1: DAP Lifecycle Primitives and Adapter Probe [STATUS: DONE]
- Goal: Verify adapter termination/PID behavior and add typed DAP primitives for PID tracking, `terminate`, and exit waiting.
- Tasks:
  - [x] Probe `lldb-dap` 19.1.1 and `gdb -i dap` 15.1 on a running and breakpoint-stopped target to confirm `process` event (`systemProcessId`), `SIGTERM` delivery under ptrace (`process handle SIGTERM -p true -s false` vs `handle SIGTERM nostop pass`), and GDB DAP `terminate` behavior; document verified findings in `docs/backend-notes.md`.
  - [x] Add `ProcessEvent` (`src/dap/process_event.rs`, one type per file) and register/re-export in `src/dap/mod.rs`.
  - [x] Capture `supports_terminate_request` from `DapClient::initialize()` and `systemProcessId` from incoming `process` events in `DapClient` (`src/dap/dap_client.rs`), exposing `debuggee_pid() -> Option<u32>` and `supports_terminate_request() -> bool`.
  - [x] Add `EventHub::has_exited(&self) -> bool` and `EventHub::wait_for_exit(&self, timeout: Duration) -> Result<(), DapError>` in `src/dap/event_hub.rs` (matching `exited` or `terminated` events without discarding unrelated events prematurely).
  - [x] Add `DapClient::terminate(&mut self)` (bounded timeout), `DapClient::wait_for_exit(&mut self, timeout: Duration)`, `DapClient::has_exited(&self) -> bool`, and `DapClient::force_kill_adapter(&mut self)` in `src/dap/dap_client.rs`.
  - [x] Add fake-adapter tests in `tests/dap_test.rs` covering `process` PID capture, `supports_terminate_request`, `terminate`, `wait_for_exit`, and `has_exited`.
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass with all new DAP tests green and `docs/backend-notes.md` updated.

### Phase 2: Backend Stop/Kill Hooks and Safe Process Signaling [STATUS: DONE]
- Goal: Implement backend-aware graceful stop (with timeout escalation) and immediate force-kill across `LldbAdapter` and `GdbAdapter`.
- Tasks:
  - [x] Add `StopOutcome` enum (`Graceful`, `ForceKilled`, `ForceKilledAfterTimeout`) in `src/backend/stop_outcome.rs` and re-export from `src/backend/mod.rs`.
  - [x] Add `SignalKind` enum (`Terminate`, `Kill`) and safe signaling helper in `src/backend/signal_kind.rs` and `src/backend/process_signal.rs` invoking the system `kill` binary with zero `unsafe` (treating already-exited processes cleanly).
  - [x] Add shared stop/kill orchestration helper in `src/backend/termination.rs` (interruptible exit wait, PID signaling, bounded `disconnect(true)`, adapter reap) so LLDB and GDB share common teardown logic without duplication.
  - [x] Extend `BackendAdapter` in `src/backend/backend_adapter.rs` with `stop_target(&self, client: &mut DapClient, stopped_thread_id: Option<i64>, kill: bool, grace_timeout: Duration, interrupted: &AtomicBool) -> Result<StopOutcome, BackendError>`.
  - [x] Implement `stop_target` (and any verified `SIGTERM` pass-through startup configuration from Phase 1) in `src/backend/lldb_adapter.rs` and `src/backend/gdb_adapter.rs`.
  - [x] Add unit tests in `src/backend/lldb_adapter_test.rs`, `src/backend/gdb_adapter_test.rs`, and `src/backend/process_signal_test.rs` (or `termination_test.rs`).
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass with backend stop/kill unit tests green and zero `unsafe` introduced.

### Phase 3: Engine `start()` / `stop()` Lifecycle and Reporting [STATUS: DONE]
- Goal: Wire `DebugSession::start()` and `DebugSession::stop(kill, timeout)` with restartable session state and structured text/JSON reporting.
- Tasks:
  - [x] Rename `DebugSession::run()` to `DebugSession::start()` in `src/engine/debug_session.rs` and update `EngineError` messages in `src/engine/error.rs` to reference `start()`.
  - [x] Add `DEFAULT_STOP_TIMEOUT` (`5s`) and `DebugSession::stop(&mut self, kill: bool, timeout_override: Option<Duration>) -> Result<StopOutcome, EngineError>` in `src/engine/debug_session.rs`:
    - Return `EngineError::SessionNotRunning` if no session is active (`self.client.is_none()`).
    - Kill pending `curl_handles` started during the run.
    - If `client.has_exited()` is already true, disconnect cleanly and report graceful stop.
    - Otherwise delegate to `adapter.stop_target(...)` using `kill`, `timeout_override.unwrap_or(DEFAULT_STOP_TIMEOUT)`, and `self.interrupted`.
    - Clear `client`, `adapter`, `current_stop`, and `last_return` while preserving `target` and `breakpoints` so `start()` can be called again (and `set_target` / `add_breakpoint` work again while stopped).
  - [x] Extend `Reporter` (`src/report/reporter.rs`), `ReportEvent` (`src/report/report_event.rs`), `TextReporter` (`src/report/text_reporter.rs`), and `JsonReporter` (`src/report/json_reporter.rs`) with `on_target_start(&mut self, program: &str)` (`ReportEvent::TargetStart`) and `on_target_stop(&mut self, outcome: StopOutcome)` (`ReportEvent::TargetStop { killed: bool, escalated: bool }`), leaving breakpoint `ReportEvent::Stop` unchanged.
  - [x] Emit `on_target_start` from `DebugSession::start()` and `on_target_stop` from `DebugSession::stop(...)`.
  - [x] Add/update unit tests in `src/report/text_reporter_test.rs`, `src/report/json_reporter_test.rs`, and `src/engine/debug_session_test.rs`.
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass with all engine and reporter unit tests green.

### Phase 4: Starlark Builtins (`start()` and `stop(kill = False, timeout = None)`) [STATUS: DONE]
- Goal: Replace `run()` with `start()`, expose `stop(kill = False, timeout = None)` in Starlark, and migrate existing tests from `run()`.
- Tasks:
  - [x] Update `RecordedAction` in `src/script/recorded_action.rs`: replace `RecordedAction::Run` with `RecordedAction::Start` (`start()`) and add `RecordedAction::Stop { kill: bool, timeout: Option<Duration> }` (`stop(...)`).
  - [x] Update `src/script/builtins/target_builtins.rs`: replace `fn run` with `fn start` and add `fn stop(#[starlark(default = false)] kill: bool, #[starlark(default = NoneOr::None)] timeout: NoneOr<&str>, eval: &mut Evaluator) -> anyhow::Result<NoneType>` with duration validation via `parse_duration`.
  - [x] Update doctest in `src/script/evaluate.rs` from `run()` to `start()`.
  - [x] Migrate existing tests from `run()` to `start()` in `tests/script_test.rs`, `tests/vars_test.rs`, `tests/gdb_test.rs`, `tests/web_test.rs`, and `tests/robustness_test.rs`; rename `stop = wait_break(...)` local variables to `hit = wait_break(...)` where needed to avoid shadowing the `stop()` builtin.
  - [x] Add check-mode tests in `tests/script_test.rs` for `start()`, `stop()`, `stop(kill = True)`, `stop(kill = False, timeout = "2s")`, invalid `timeout` argument rejection, and confirming `run()` is rejected as undefined.
- Done when: `./scripts/lint.sh && ./scripts/test.sh` pass (including doctests).

### Phase 5: End-to-End Lifecycle Tests, Examples, and Docs [STATUS: DONE]
- Goal: Verify live graceful stop, force-kill, timeout escalation, and restart on both LLDB and GDB, and update examples and documentation.
- Tasks:
  - [x] Update all existing scripts under `examples/*/dbacs/*.dbac` to use `start()` instead of `run()` and rename `stop = wait_break(...)` locals to `hit = wait_break(...)` so users never hit Starlark shadowing when adding `stop()`.
  - [x] Add `examples/web_server/dbacs/web_restart.dbac` demonstrating `start()` -> `wait_http()` -> `curl()` -> `stop()` -> `start()` -> `wait_http()` -> `curl()` -> `stop(kill = True)`, and update `examples/web_server/debug.sh` usage comments.
  - [x] Add integration test suite `tests/lifecycle_test.rs` testing on both `--backend lldb` and `--backend gdb`:
    - Start a server (`examples/web_server`), serve a request, call `stop()`, restart with `start()` on the same port, serve a second request and hit a breakpoint, then `stop(kill = True)`.
    - Call `stop(kill = True)` while stopped at a breakpoint.
    - Call `stop()` after a short CLI binary (`examples/cli_simple`) has already exited, then `start()` again cleanly.
    - Calling `stop()` before `start()` (or twice in a row) fails with exit code `1`.
    - `--format json` emits `target_start` and `target_stop` NDJSON events.
  - [x] Add `web_restart.dbac` to `--check` and end-to-end coverage in `tests/examples_test.rs`.
  - [x] Update `README.md` (Builtin Reference replacing `run()` with `start()` and documenting `stop(kill = False, timeout = None)`, NDJSON Output Events table adding `target_start` and `target_stop`, Quickstart, and a note against naming variables `stop` to avoid shadowing `stop()`) and update `docs/adding-a-language.md` (`DebugSession::start()` reference).
- Done when: `./scripts/build.sh && ./scripts/fixtures-build.sh && ./scripts/lint.sh && ./scripts/test.sh` pass, and smoke-running `./examples/cli_simple/debug.sh`, `./examples/return_value/debug.sh`, and `./examples/web_server/debug.sh web_restart` all succeed.

---

## Unknowns, Risks, Assumptions

- **Shadowing pitfall**: Existing `.dbac` scripts used `stop = wait_break(...)`. Once `stop()` is a global Starlark builtin, assigning `stop = ...` shadows it in the module and breaks any subsequent `stop()` call. Phases 4 and 5 rename those locals to `hit` across examples, tests, and docs.
- **Ptrace signal interception**: By default, `lldb` and `gdb` intercept external `SIGTERM` and pause the debuggee instead of delivering the signal. Phase 1 verifies the exact pass-through settings (`process handle SIGTERM -p true -s false` on LLDB, `handle SIGTERM nostop pass` or native DAP `terminate` on GDB) before Phase 2 locks in the adapter code.
- **GDB `process` event PID**: Need to confirm in Phase 1 whether `gdb -i dap` 15.1 emits `process.systemProcessId`; if absent, `GdbAdapter` relies on DAP `terminate` for graceful stop and `disconnect(terminateDebuggee = true)` + adapter reap for force-kill.
- **Target/breakpoint state across restarts**: Assumption is that `stop()` preserves `target` and `breakpoints` so `start()` restarts cleanly with zero boilerplate, while `target(...)` and `breakpoint(...)` remain callable between `stop()` and the next `start()`. If switching to a completely different binary in one script later needs resetting breakpoints, a `clear_breakpoints()` helper can be added separately (YAGNI for now).
- **Platform assumption**: Safe signaling via `kill -TERM` / `kill -KILL` targets Linux/Unix (matching current `lldb-dap`/`gdb` environment). Windows support is out of scope.
