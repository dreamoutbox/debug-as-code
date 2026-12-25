# Backend Notes (Phase 0 Spike)

Verified findings from driving `lldb-dap`, `gdb -i dap`, and `starlark` against
`tests/fixtures/simple` (Rust 2024 edition, `debug = true`, `opt-level = 0`).

## Verified Tool and Crate Versions

| Component | Version / Source | Notes |
|---|---|---|
| `rustc` | `1.100.1 (20ddd0171 2026-11-25)` | Host `x86_64-unknown-linux-gnu` |
| `cargo` | `1.100.1 (3acc79c0c 2026-11-05)` | Edition 2024 |
| `lldb-dap` | LLVM `19.1.1` (Debian/Ubuntu `lldb-19 1:19.1.1-1ubuntu1~24.04.2`) | No `--version` flag; passing unknown flags starts stdio DAP loop and blocks. Read version from `initialize` response `body.__lldb.version` or `lldb-19 --version`. |
| `gdb` | `GNU gdb 15.1` (`15.1-1ubuntu1~24.04.1`) | Invoked as `gdb -i dap` |
| `starlark` | `0.14.3` (default features) | Compiles cleanly on `rustc 1.100.1` / edition 2024 |
| `allocative` | `0.3.7` | Required directly for `#[derive(Allocative)]` (not re-exported by `starlark 0.14.3`) |
| `anyhow` | `1.0.105` | Used at `starlark` module boundary; `starlark::Error` does not implement `std::error::Error`, convert via `starlark::Error::into_anyhow` |

Both debuggers ran under standard user permissions (including inside the sandboxed test environment) without elevated privileges.

---

## DAP Message Sequences

Both adapters use standard `Content-Length: <n>\r\n\r\n<json>` framing over stdio.
However, their startup and configuration ordering differ in a critical way.

### `lldb-dap` (LLVM 19.1.1)

Standard DAP sequence works cleanly:

1. `-> initialize` (`clientID`, `adapterID: "lldb"`, `pathFormat: "path"`, `linesStartAt1: true`, `columnsStartAt1: true`, `supportsVariableType: true`)
2. `<- response initialize` (capabilities include `supportsConfigurationDoneRequest: true`, `supportsFunctionBreakpoints: true`, `supportTerminateDebuggee: true`, `__lldb.version: "lldb version 19.1.1"`)
3. `-> launch`:
   - `program`: absolute path to debug binary
   - `args`: `[]`
   - `cwd`: working directory
   - `env`: **array of strings** `["KEY=VALUE", ...]`
   - `stopOnEntry`: `false`
   - `initCommands`: `["command script import \"<sysroot>/lib/rustlib/etc/lldb_lookup.py\""]`
4. `<- response launch` (`success: true`)
5. `<- event process` (`systemProcessId`)
6. `<- event initialized`
7. `-> setBreakpoints` (`source.path`, `breakpoints: [{"line": 22}, ...]`) -> returns `verified: true` with `column`, `line`, `instructionReference`
8. `-> setFunctionBreakpoints` (`breakpoints: [{"name": "compute_score"}]`) -> bare function names resolve immediately (`verified: true`)
9. `-> configurationDone` -> `success: true`
10. `<- event stopped` (`reason: "breakpoint"`, `hitBreakpointIds: [1]`, `allThreadsStopped: true`, `threadId`)
11. Inspection cycle: `threads` -> `stackTrace` -> `scopes` -> `variables` / `evaluate`
12. Stepping cycle: `next` / `stepIn` / `stepOut` / `continue` -> `<- event continued` -> `<- event stopped` (`reason: "step"` or `"breakpoint"`)
13. Exit: `<- event exited` (`exitCode: 0`) and `<- event terminated` -> `-> disconnect` (`terminateDebuggee: true`)

Scopes returned by `lldb-dap`: `Locals` (`presentationHint: "locals"`), `Globals` (no hint), `Registers` (`presentationHint: "registers"`).
Note: function arguments appear inside `Locals` (there is no separate `Arguments` scope).
`Registers` contains 3 large nested groups (`General Purpose Registers`, `Floating Point Registers`, `Advanced Vector Extensions`); avoid eagerly expanding `Registers`.

### `gdb -i dap` (GNU gdb 15.1)

**Critical quirk**: `gdb -i dap` emits `event initialized` **immediately after** `response initialize`, before `launch` is sent.

- Sending `launch` with `stopAtBeginningOfMainSubprogram: false` and then sending `setBreakpoints` / `setFunctionBreakpoints` / `configurationDone` races with the running inferior and returns `success: false, message: "notStopped"` for later requests.
- Sending `setBreakpoints` before `launch` marks them `verified: false, reason: "pending"`; source breakpoints still hit, but bare function names never resolved in our test.

**Recommended working sequence for `gdb -i dap`**:

1. `-> initialize` (`clientID`, `adapterID: "gdb"`, `pathFormat: "path"`, `linesStartAt1: true`, `columnsStartAt1: true`, `supportsVariableType: true`)
2. `<- response initialize`
3. `<- event initialized` (arrives immediately; do not treat it as post-launch)
4. `-> launch`:
   - `program`: absolute path to debug binary
   - `args`: `[]`
   - `cwd`: working directory
   - `env`: **JSON object** `{"KEY": "VALUE", ...}`
   - `stopAtBeginningOfMainSubprogram`: `true`
5. `<- response launch` (`success: true`)
6. `<- event stopped` (stopped at `main` entry, `hitBreakpointIds: [1]`, `threadId: 1`)
7. `-> setBreakpoints` -> resolves immediately (`verified: true`)
8. `-> setFunctionBreakpoints` -> use **fully-qualified Rust names** (e.g. `"simple::compute_score"`, `"simple::verify_user"`) for `verified: true`. Bare `"compute_score"` stayed `verified: false, reason: "pending"`.
9. `-> configurationDone` -> `success: true`
10. `-> continue` (resume from initial `main` stop)
11. `<- event stopped` at user breakpoints
12. Inspection / stepping cycle: `threads` -> `stackTrace` -> `scopes` -> `variables` / `evaluate`, `next` / `stepIn` / `stepOut` / `continue`
13. Exit: `<- event exited` (`exitCode: 0`) and `<- event terminated` -> `-> disconnect` (`terminateDebuggee: true`)

Scopes returned by `gdb -i dap`: `Arguments` (`presentationHint: "arguments"`), `Locals` (`presentationHint: "locals"`), `Registers` (`presentationHint: "registers"`).
`Registers` contains 59 flat register entries (including `ymm0`-`ymm15`); skip it when showing locals.
Note: `gdb -i dap` does not emit `continued` events after `next` / `stepIn` / `stepOut`, only `stopped`. It also emits GDB startup banner lines as `output` events (`category: "stdout"`).

---

## Return-Value Retrieval After `stepOut`

Both backends can retrieve both **primitive** (`i32`) and **struct** (`AuthResult`) return values after `stepOut`, but they expose them **differently** from the initial plan assumption.

### Summary Table

| Backend | Separate `"Return"` scope? | Variable in `Locals`? | Exact Working Mechanism |
|---|---|---|---|
| `gdb -i dap` 15.1 | No | Yes: `name = "(return)"` | Read `"(return)"` from `Locals` scope via `variables` |
| `lldb-dap` 19.1.1 | No | No | `evaluate` with `context: "repl"` using `thread info` (or Python `lldb.thread.GetStopReturnValue()`) |

### `gdb -i dap` 15.1 (verified)

After `stepOut`, `Locals` contains a variable literally named `"(return)"`:

- **Primitive (`compute_score() -> i32`, value `35`)**:
  ```json
  {"variablesReference": 0, "name": "(return)", "value": "35", "type": "i32"}
  ```
- **Struct (`verify_user() -> AuthResult`)**:
  ```json
  {"variablesReference": 3, "name": "(return)", "value": "", "namedVariables": 3, "type": "simple::auth_result::AuthResult"}
  ```
  Expanding `variablesReference: 3` via `variables` yields:
  ```json
  [
    {"variablesReference": 0, "name": "allowed", "value": "true", "type": "bool"},
    {"variablesReference": 0, "name": "reason", "value": "\"hello alice (level-3, tags=3)\"", "type": "alloc::string::String"},
    {"variablesReference": 0, "name": "score", "value": "35", "type": "i32"}
  ]
  ```

### `lldb-dap` 19.1.1 (verified)

`lldb-dap` 19.1.1 does **not** include a return-value entry in `Locals` (tested on `Vec::len -> usize`, `compute_score -> i32`, and `verify_user -> AuthResult`).
`evaluate("(Return Value)", context: "repl")` fails with `use of undeclared identifier 'Return'`.

However, LLDB itself does capture the stop return value and exposes it via `evaluate` with `context: "repl"` right after `stepOut`:

- **`evaluate("thread info", frameId, context: "repl")`**:
  - Primitive (`compute_score -> i32`):
    ```text
    (lldb) thread info
    thread #1: tid = 104, ... stop reason = step out
    Return value: (int) $0 = 35
    ```
  - Struct (`verify_user -> AuthResult`):
    ```text
    (lldb) thread info
    thread #1: tid = 114, ... stop reason = step out
    Return value: (simple::auth_result::AuthResult) $0 = {allowed:true, reason:"hello alice (level-3, tags=3)", score:35}
    ```
- **Structured Python alternative (`evaluate("script ...", frameId, context: "repl")`)**:
  `lldb.thread.GetStopReturnValue()` returns an `SBValue` with `IsValid()`, `GetTypeName()`, `GetValue()`, `GetSummary()`, and `GetChildAtIndex(i)`:
  - Struct children: `[('allowed', 'true', None), ('reason', None, '"hello alice (level-3, tags=3)"'), ('score', '35', None)]`.

**Recommendation for Phase 5**: In `Backend::Lldb`, immediately after a `stepOut` stop, call `evaluate` (`context: "repl"`, expression `"thread info"`) and parse the `Return value:` line (note: `$0 = ...` uses LLDB's pretty-printers, so both primitives and Rust structs format cleanly). Also check `Locals` for `"(return)"` / `"(Return Value)"` in case a newer `lldb-dap` (LLVM 20+) adds native DAP return-value variables.

Note: No gdb/MI fallback is needed for return values; both DAP adapters cover both primitives and structs cleanly with the backend-specific extraction above.

---

## Rust Pretty-Printing Setup

Discover paths dynamically at runtime from `rustc` (do not hardcode toolchain paths):

```sh
SYSROOT="$(rustc --print sysroot)"
ETC_DIR="$SYSROOT/lib/rustlib/etc"
COMMIT="$(rustc -vV | sed -n 's/commit-hash: \([a-zA-Z0-9_]*\)/\1/p')"
```

Files present in `<sysroot>/lib/rustlib/etc/`:
- LLDB: `lldb_lookup.py`, `lldb_providers.py`, `rust_types.py`
- GDB: `gdb_load_rust_pretty_printers.py`, `gdb_lookup.py`, `gdb_providers.py`, `rust_types.py`

### `lldb-dap` (matches `<sysroot>/bin/rust-lldb`)

Pass via `launch.arguments.initCommands`:

```json
[
  "command script import \"<sysroot>/lib/rustlib/etc/lldb_lookup.py\""
]
```

Comparison at `simple::verify_user` line 27:

| Variable | Without `lldb_lookup.py` | With `lldb_lookup.py` |
|---|---|---|
| `user` (`&User`) | `0x7fff...` (raw pointer) | `0x7fff... {id:42, name:"alice", roles:size=2}` |
| `token` (`String`) | `alloc::string::String @ 0x...` | `"secret-token"` (children `[0]..[11]` chars) |
| `tags` (`Vec<String>`) | `alloc::vec::Vec<...> @ 0x...` | `size=3` (children `[0]="debug"`, `[1]="spike"`, `[2]="alice"`) |
| `note` (`Option<String>`) | `core::option::Option<...> @ 0x...` (`$variants$`) | `Some("level-3")` (child `0="level-3"`) |

### `gdb -i dap` (matches `<sysroot>/bin/rust-gdb`)

Pass flags and environment variable when spawning `gdb`:

- CLI flags:
  - `-i dap`
  - `--directory=<sysroot>/lib/rustlib/etc`
  - `-iex "add-auto-load-safe-path <sysroot>/lib/rustlib/etc"`
  - `-iex "set substitute-path /rustc/<commit> <sysroot>/lib/rustlib/src/rust"` (when commit hash is non-empty)
- Environment:
  - Append `<sysroot>/lib/rustlib/etc` to `PYTHONPATH`

Comparison at `simple::verify_user` line 27:

| Variable | Without Rust printers | With Rust printers |
|---|---|---|
| `token` (`String`) | `value: ""` (opaque struct) | `value: "\"secret-token\""` |
| `tags` (`Vec<String>`) | `value: ""` (opaque struct) | `value: "Vec(size=3)"` (children `[0]="debug"`, `[1]="spike"`, `[2]="alice"`) |
| `greeting` (`String`) | `value: ""` | `value: "\"hello alice\""` |
| `note` (`Option<String>`) | `value: ""` (child `Some`) | `value: ""` (child `Some`, expands to inner `"level-3"`) |

Note on `evaluate(..., context: "watch")`:
- Works for `level`, `user.name`, `user.roles`, `token`, `greeting`, `tags` in both adapters.
- Fails cleanly when a variable is not yet declared/initialized at the stopped line (e.g. `note` at line 22):
  - `lldb-dap`: `unexpected namespace name 'note': expected expression`
  - `gdb -i dap`: `No symbol 'note' in current context`

---

## Starlark Host Pattern (`starlark 0.14.3`, Edition 2024)

Tested in a standalone Rust 2024 crate on `rustc 1.100.1` with zero warnings:

```toml
[dependencies]
allocative = "0.3.7"
anyhow = "1.0"
starlark = "0.14.3"
```

### API changes from `0.13` to `0.14.3` to keep in mind for Phase 2+

- `Module::new()` is removed; use `Module::with_temp_heap(|module| { ... })`.
- `MethodsStatic::new()` now takes `(name, init)`; use `starlark::methods_static!(RES = my_methods); Some(RES.methods())`.
- `StarlarkValue::get_attr` and `has_attr` take `heap: Heap<'v>` **by value** (not `&'v Heap`).
- `starlark::Error` does not implement `std::error::Error`; map with `starlark::Error::into_anyhow`.
- `Evaluator` exposes both `eval.extra: Option<&'a dyn AnyLifetime<'e>>` (pair with `RefCell`/`Mutex` inside `HostState`) and `eval.extra_mut: Option<&'a mut dyn AnyLifetime<'e>>`.

### Minimal verified skeleton

```rust
#[derive(Debug, Default, ProvidesStaticType)]
struct HostState {
    actions: RefCell<Vec<String>>,
}

#[derive(Debug, Clone, ProvidesStaticType, NoSerialize, Allocative)]
struct StopValue {
    file: String,
    line: i32,
}

impl fmt::Display for StopValue { /* ... */ }

starlark_simple_value!(StopValue);

#[starlark_value(type = "Stop")]
impl<'v> StarlarkValue<'v> for StopValue {
    fn get_methods() -> Option<&'static Methods> {
        methods_static!(RES = stop_methods);
        Some(RES.methods())
    }

    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        match attribute {
            "file" => Some(heap.alloc_str(&self.file).to_value()),
            "line" => Some(heap.alloc(self.line)),
            _ => None,
        }
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        matches!(attribute, "file" | "line")
    }

    fn dir_attr(&self) -> Vec<String> {
        vec!["file".to_string(), "line".to_string()]
    }
}

#[starlark_module]
fn stop_methods(builder: &mut MethodsBuilder) {
    fn summary(this: &StopValue) -> anyhow::Result<String> {
        Ok(format!("{}:{}", this.file, this.line))
    }
}

#[starlark_module]
fn dbac_builtins(builder: &mut GlobalsBuilder) {
    fn wait_break(
        location: &str,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<StopValue> {
        let state = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<HostState>())
            .ok_or_else(|| anyhow::anyhow!("missing HostState in eval.extra"))?;
        state.actions.borrow_mut().push(format!("wait_break({location})"));
        // ...
    }
}

let ast = AstModule::parse("spike.dbac", source.to_string(), &Dialect::Standard)
    .map_err(starlark::Error::into_anyhow)?;
let globals = GlobalsBuilder::standard().with(dbac_builtins).build();
let state = HostState::default();
let output = Module::with_temp_heap(|module| -> anyhow::Result<String> {
    let mut eval = Evaluator::new(&module);
    eval.extra = Some(&state);
    let value = eval.eval_module(ast, &globals).map_err(starlark::Error::into_anyhow)?;
    Ok(value.to_string())
})?;
```

---

## Risks, Caveats, and Recommendations

1. **Adapter `launch.env` schema differs**: `lldb-dap` expects `["K=V", ...]`; `gdb -i dap` expects `{"K": "V"}`. Keep serialization inside `src/backend/lldb.rs` and `src/backend/gdb.rs`.
2. **`gdb -i dap` initialization timing**: Always pass `stopAtBeginningOfMainSubprogram: true`, wait for the initial `stopped`, set breakpoints + `configurationDone`, then send `continue`. If the user explicitly wants to run straight to a breakpoint, that initial `continue` is transparent.
3. **`gdb -i dap` function breakpoints**: Require qualified Rust names (`crate::module::fn`). Bare names stay `pending` in gdb 15.1. Document this clearly for users or note that `lldb` accepts both.
4. **`lldb-dap` return values**: Depend on `evaluate("thread info", context: "repl")` on LLVM 19.1.1. Guard parsing carefully and surface the raw output on format mismatch. Keep a check for `"(return)"` / `"(Return Value)"` in `Locals` for forward compatibility with newer LLVM releases.
5. **No `continued` event on `gdb -i dap`**: Do not block waiting for `continued` after stepping/continuing; wait directly for `stopped` / `exited` / `terminated`.
6. **Stepping into nested calls**: On `let score = compute_score(level * 5, user.roles.len());`, `stepIn` enters the first evaluated call (`Vec::len` in `lldb-dap`) rather than `compute_score`. Expected debugger behavior; scripts using `step_into()` should break on a clean call line or use a function breakpoint.
7. **Garbage bytes on moved/dropped values**: After `stepOut` of `verify_user` back into `main`, `token` (moved into `verify_user`) displayed garbled memory bytes in both debuggers. That is normal for moved-out locals in Rust debuginfo; do not treat it as a formatter bug.
8. **`lldb-dap` version probing**: Never run `lldb-dap --version` (it ignores the flag and hangs waiting on stdin).
9. **Build environment note**: The local shell had `RUSTC_WRAPPER=sccache` configured; in offline/sandboxed builds where the sccache daemon is unreachable, `RUSTC_WRAPPER="" cargo ...` builds cleanly.
10. **Pin `starlark` version**: `starlark` has breaking API changes across minor releases (`0.13` -> `0.14`). Pin `starlark = "0.14.3"` (or exact minor) in `Cargo.toml`.
11. **Optional `derive_more`**: Not required for `starlark_simple_value!`; implementing `std::fmt::Display` directly avoids an extra proc-macro dependency.

---

## Target Stop and Kill Behavior

Verified against `examples/web_server` (`axum` + `tokio`, debug build):

| Backend | `supportsTerminateRequest` | `supportTerminateDebuggee` | `process.systemProcessId` | Graceful Stop Mechanism |
|---|---|---|---|---|
| `lldb-dap` (LLVM 19.1.1) | Not advertised | `true` | Emitted during `launch` | Pass `postRunCommands: ["process handle SIGTERM -p true -s false"]` in `launch`, continue if stopped, send `SIGTERM` to PID |
| `gdb -i dap` (GNU 15.1) | `true` | `true` | Emitted during `launch` | Pass `-iex "handle SIGTERM nostop pass"`, send DAP `terminate` request |

Notes:
- On `lldb-dap` 19.1.1, `postRunCommands: ["process handle SIGTERM -p true -s false"]` lets external `SIGTERM` pass directly to the debuggee without pausing in the debugger; `kill -TERM <pid>` produces `event exited` followed by `event terminated`.
- On `gdb -i dap` 15.1, DAP `terminate` stops all threads cleanly and emits `event exited`, `event terminated`, and `response terminate (success: true)`.
- If graceful exit times out (or when `stop(kill = True)` is requested), escalate with `SIGKILL` to the debuggee PID (when known), bounded `disconnect(terminateDebuggee = true)`, and adapter process reap.

---

## Multi-Line Return Values and Caller-Frame Inspection

### `lldb-dap` `thread info` Multi-Line Summary Blocks

On `alloc::string::String` (and similarly `Option`/`Vec`), `lldb-dap` 19.1.1's
`evaluate("thread info", frameId, context: "repl")` prints a summary followed
by an opening brace for the child block:

```text
Return value: (alloc::string::String) $0 = "Hello, abc!" {
  vec = size=11 {
    buf = {inner:{ptr:{pointer:"Hello, abc!"}, cap:{0:16}, alloc:{}}, _marker:{}}
    len = 11
  }
}
```

`parse_thread_info_return_value` counts unquoted `{`/`}` (tracking quotes and
escapes), strips an unbalanced trailing `{` to keep the clean summary
(`"Hello, abc!"`), and collapses brace-only multi-line struct dumps (`$0 = {\n
... \n}`) onto a single line.

### Caller-Frame `stackTrace`, `scopes`, and `args` Isolation

Verified against `examples/cli_simple` stopped in `cli_simple::compute_score`
(called by `verify_user` from `main`):

| Behavior | `lldb-dap` (LLVM 19.1.1) | `gdb -i dap` (GNU 15.1) |
| --- | --- | --- |
| `stackTrace(0, 20)` | Returns 20 frames including std/runtime (`#0 compute_score`, `#1 verify_user`, `#2 main`) | Returns 3 frames (`#0 compute_score`, `#1 verify_user`, `#2 main`) |
| `evaluate(expr, frame1, "watch")` | Resolves caller-frame variables directly even before `scopes(frame1)` | Resolves caller-frame variables directly |
| Separate `Arguments` scope | No (args and locals merged into `Locals`) | Yes (`Arguments` and `Locals`; frame with no args omits `Arguments`) |
| `evaluate("frame variable --no-locals", frameId, "repl")` | **Ignores `frameId`** and uses LLDB's internally selected frame | Not needed (uses DAP `Arguments` scope) |

Because `lldb-dap` 19.1.1 updates its internally selected frame when handling
`scopes(frameId)`, `LldbAdapter::extract_frame_args` calls
`client.scopes(frame_id)?` immediately before
`client.evaluate("frame variable --no-locals", Some(frame_id), "repl")?` and
parses the top-level entries with `parse_frame_variables`.
