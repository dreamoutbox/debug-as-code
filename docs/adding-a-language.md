# Adding a Language or Debugger Backend

`dbac` separates Starlark script execution (`src/script/`), DAP wire transport
(`src/dap/`), and session orchestration (`src/engine/`) from debugger-specific
behavior (`src/backend/`). Adding a new language usually means either reusing
an existing native adapter (`LldbAdapter` / `GdbAdapter`) or implementing
`BackendAdapter` for a new DAP server.

## Files Involved

| File | Responsibility |
| --- | --- |
| `src/script/backend_kind.rs` | `BackendKind` enum and `as_str()` identifier used in scripts and logs. |
| `src/script/validation.rs` | `parse_backend()` mapping the `backend = "..."` string in `target(...)` to `BackendKind`. |
| `src/cli/backend_override.rs` | `BackendOverride` clap `ValueEnum` backing `--backend`. |
| `src/main.rs` | `backend_from_override()` converting `BackendOverride` to `BackendKind`. |
| `src/backend/backend_adapter.rs` | `BackendAdapter` trait defining adapter command, launch payload, startup sequence, scopes, and return-value extraction. |
| `src/backend/factory.rs` | `adapter_for()` constructing `Box<dyn BackendAdapter>` for a `BackendKind`. |
| `src/backend/mod.rs` | Module declarations and re-exports for adapters (one type per file). |
| `src/backend/breakpoints.rs` | Shared `register_breakpoints()` helper for `file:line` and function breakpoints. |
| `src/backend/variable_format.rs` | Shared `format_variable_value()` / `format_children()` helpers (bounded at `MAX_EXPAND_DEPTH = 2`). |
| `src/backend/error.rs` | `BackendError` (`UnsupportedBackend`, `Dap`, `Io`, `ReturnValueNotFound`, `InvalidTarget`, `NoActiveThread`). |

If a backend exposes an identifier that is not yet wired, `adapter_for()` in
`src/backend/factory.rs` is the single factory dispatch point, and
`BackendError::UnsupportedBackend(BackendKind)` exists for stubbing or feature
gating during bring-up.

## The `BackendAdapter` Contract

Defined in `src/backend/backend_adapter.rs`:

```rust
pub trait BackendAdapter {
    fn kind(&self) -> BackendKind;
    fn command(&self) -> String;
    fn args(&self) -> Vec<String>;
    fn adapter_env(&self) -> Vec<(String, String)>;
    fn launch_args(&self, spec: &ResolvedTarget) -> Value;
    fn startup(
        &self,
        client: &mut DapClient,
        spec: &ResolvedTarget,
        breakpoints: &[BreakLocation],
        timeout: Duration,
    ) -> Result<(), BackendError>;
    fn local_scope_names(&self) -> &'static [&'static str];
    fn extract_return_value(
        &self,
        client: &mut DapClient,
        frame_id: i64,
        locals: &[Variable],
    ) -> Result<Option<String>, BackendError>;
}
```

Method responsibilities:

- `kind()`: returns the `BackendKind` handled by this adapter.
- `command()` / `args()` / `adapter_env()`: describe how `DapClient::spawn()`
  starts the adapter subprocess (for example `lldb-dap` with no args, or
  `gdb -i dap` with `PYTHONPATH` pointing at `rustc`'s `rustlib/etc`).
- `launch_args(spec)`: serializes `ResolvedTarget` (`program`, `args`, `env`,
  `cwd`) into the JSON object expected by that adapter's DAP `launch` request.
  Adapters disagree on details such as `env` schema (`["K=V"]` for `lldb-dap`
  vs. `{"K": "V"}` for `gdb -i dap`).
- `startup(client, spec, breakpoints, timeout)`: executes the exact DAP
  handshake sequence (`initialize`, `launch`, `wait_for_initialized`,
  `breakpoints::register_breakpoints`, `configuration_done`, plus any initial
  `continue_exec` if the adapter stops at entry like `gdb -i dap`).
- `local_scope_names()`: scope names inspected by `show_locals()` and
  return-value lookup (for example `["Locals"]` for `lldb-dap` and
  `["Arguments", "Locals"]` for `gdb -i dap`). Skipping `"Registers"` keeps
  output compact.
- `extract_return_value(client, frame_id, locals)`: reads the return value
  right after a `stepOut` stop. Reuse `variable_format::format_variable_value()`
  to expand compound DAP variables safely.

See `docs/backend-notes.md` for verified protocol differences between
`lldb-dap` and `gdb -i dap`.

## Recipe: Adding C++

No new `BackendAdapter` or `BackendKind` variant is required because C++ debug
binaries use DWARF debuginfo and run directly under both `LldbAdapter` and
`GdbAdapter`.

1. Add a fixture under `tests/fixtures/cpp_simple/` compiled with `-g -O0`
   (matching the debug build requirement for Rust fixtures).
2. Write a `.dbac` script referencing the compiled binary and source lines:
   - Prefer `function = "ns::fn_name"` for function breakpoints so both LLDB
     and GDB resolve them cleanly.
   - Note that `LldbAdapter::new()` and `GdbAdapter::new()` silently skip Rust
     pretty-printer setup when `rustc` scripts are absent; C++ standard library
     types still use the debugger's built-in formatters.
3. Add an integration test (for example `tests/cpp_test.rs`) exercising both
   `--backend lldb` and `--backend gdb` (check `command -v g++` or fail clearly
   when the compiler is not installed in the environment).
4. Optional: add `examples/cpp_simple.dbac` and document the C++ fixture build
   step in `README.md`.

## Recipe: Adding Go (`dlv dap`)

Delve ships a native DAP server (`dlv dap`).

1. Wire the new backend variant:
   - Add `Go` (or `Dlv`) to `BackendKind` in `src/script/backend_kind.rs` and
     update `as_str()` to return `"dlv"`.
   - Accept `"dlv"` in `parse_backend()` in `src/script/validation.rs` (and
     update the `ScriptError::UnknownBackend` message in `src/script/error.rs`).
   - Add `Dlv` to `BackendOverride` in `src/cli/backend_override.rs` and map
     it in `backend_from_override()` in `src/main.rs`.
2. Create `src/backend/dlv_adapter.rs` implementing `BackendAdapter` for
   `DlvAdapter` (one type per file, register in `src/backend/mod.rs`, add arm
   in `src/backend/factory.rs`):
   - `command()`: `"dlv"`.
   - `args()`: `["dap"]` (verify whether your target Delve version speaks DAP
     on stdio or requires a TCP listener; if TCP-only, transport support must
     be added in `src/dap/transport.rs`).
   - `launch_args(spec)`: set `"mode": "exec"`, `"program"`, `"args"`, `"cwd"`,
     and `"env"` as a JSON object `{"KEY": "VALUE"}`.
   - `startup(...)`: follow Delve's `initialize` -> `launch` ->
     `initialized` -> `setBreakpoints` / `setFunctionBreakpoints` ->
     `configurationDone` sequence, reusing `breakpoints::register_breakpoints`.
   - `local_scope_names()`: `["Locals"]` (verify whether Delve separates
     `"Arguments"` on your version).
   - `extract_return_value(...)`: inspect `locals` for Delve's return-value
     variable (for example `~r0`) and fall back to `Ok(None)` if absent; use
     `variable_format::format_variable_value()` for struct returns.
3. Build your Go fixture with `-gcflags="all=-N -l"` so optimizations and
   inlining do not hide locals or break `step_out()`.
4. Keep `DebugSession` path resolution in mind: `DebugSession::start()` calls
   `rustc_info::resolve_path()` to turn relative `program`, `cwd`, and
   `file:line` paths into canonical paths before calling `adapter.startup()`.

## Recipe: Adding JS/TS (`vscode-js-debug` / `pwa-node`)

JavaScript/TypeScript debugging through `vscode-js-debug` (`pwa-node`) adds
source maps and multi-process adapter details.

1. Wire the backend variant across `src/script/backend_kind.rs`,
   `src/script/validation.rs`, `src/script/error.rs`,
   `src/cli/backend_override.rs`, `src/main.rs`, and `src/backend/factory.rs`
   (for example `BackendKind::Node` / `"node"`).
2. Create `src/backend/node_adapter.rs` implementing `BackendAdapter` and
   register it in `src/backend/mod.rs`:
   - `command()` / `args()`: launch the `vscode-js-debug` DAP server wrapper.
     If the server communicates over a TCP port rather than stdio, extend
     `src/dap/transport.rs` first so `DapClient` can connect to a socket.
   - `launch_args(spec)`: set `"type": "pwa-node"`, `"request": "launch"`,
     `"program"`, `"args"`, `"cwd"`, `"env"` (JSON object), and
     `"sourceMaps": true` (plus `"outFiles"` when debugging compiled
     TypeScript).
   - `startup(...)`: handle `startDebugging` reverse requests if
     `vscode-js-debug` spawns a child debug session for the target process
     (see `src/dap/dap_reverse_request.rs` and `src/dap/dap_client.rs`).
   - `local_scope_names()`: `["Local"]` (and `"Closure"` if desired; verify
     exact scope names returned by `vscode-js-debug`).
   - `extract_return_value(...)`: look for V8's `"Return value"` entry inside
     the local scope if present, formatting with `variable_format`.
3. For TypeScript, compile with `"sourceMap": true` in `tsconfig.json` and
   break on `.ts` source lines; `register_breakpoints()` passes canonicalized
   source paths to `setBreakpoints`.

## Verification Checklist

When adding any new backend or language:

1. **Unit tests** in `src/backend/<name>_adapter_test.rs` (wired with
   `#[cfg(test)] mod <name>_adapter_test;` in `src/backend/mod.rs`):
   - `command()`, `args()`, `adapter_env()`.
   - `launch_args()` JSON shape (especially `env` format and flags).
   - Return-value parsing edge cases.
2. **Script / CLI tests**:
   - Verify `parse_backend("<name>")` in `src/script/validation_test.rs`.
   - Verify `--backend <name>` in `tests/cli_test.rs` (including `--check`).
3. **Fixture and integration tests**:
   - Add a minimal fixture under `tests/fixtures/<lang>/`.
   - Add `tests/<lang>_test.rs` covering `breakpoint` (`file:line` and
     `function = "..."`), `show`, `value`, `show_locals`, `step_into`,
     `step_over`, `step_out`, `last_return`, and `resume`.
   - If the language supports HTTP servers, verify background `curl`,
     `wait_http`, and `secret_env` redaction (including `--verbose`).
4. **Docs and scripts**:
   - Record adapter quirks (initialization order, `env` schema, scope names,
     return-value mechanism) in `docs/backend-notes.md`.
   - Update `README.md` prerequisites, CLI `--backend` options, and examples.
   - Add the fixture build step to `scripts/fixtures-build.sh`.
5. **Run checks**:
   - `./scripts/fixtures-build.sh`
   - `./scripts/lint.sh`
   - `./scripts/test.sh`
