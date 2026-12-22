# Rust Rules

- Rust 2024 edition

## Error Handling
- Lib crates: `thiserror`, no `anyhow` in public APIs. Bin/app crates: `anyhow::Result` at boundaries (`main`, CLI handlers). Never mixed.
- No `unwrap`/`expect` outside tests/`main`; propagate with `?`. Unavoidable → `expect("reason")` with comment why it can't panic, never bare `unwrap()`.
- No `let _ = ...` swallowing fallible calls without a comment.
- Choosing `Option` vs `Result` vs `panic!`:
  - `Option`: obvious failure, no extra context useful (e.g. `checked_add`)
  - `Result`: recoverable, caller needs the *why* (I/O, parsing, network)
  - `panic!`: broken invariant / bug, not a runtime condition
- Prove correctness via pattern matching instead of check-then-unwrap:
  ```rust
  // good
  if let Some(value) = option { use_value(value); }
  // bad
  if option.is_some() { use_value(option.unwrap()); }
  ```

## Match Ergonomics
- No `ref`/`ref mut` in new code (2018+ ergonomics infer binding modes).
  - `if let Some(x) = opt.as_ref() {}` / `.as_mut()` — not `Some(ref x)`/`Some(ref mut x)`.
  - Already have `&mut Option<T>`? `if let Some(x) = opt {}` binds `&mut T` directly.
  - Exception: mixed by-ref/by-value struct destructure ergonomics can't express, e.g. `let Struct { ref mut a, b } = s;`.
- Don't omit variants when matching `#[non_exhaustive]` enums — list them explicitly; use wildcard only for "don't care" variants, or `if let`/`let else` if you only care about one.

## Ownership & Borrowing (perf-first)
- Borrow by default; `.clone()` is last resort — any non-trivial clone needs a one-line justification comment.
- Read-only params: `&T` (`&str`/`&[T]`/`Option<&T>`, not `&String`/`&Vec<T>`/`&Option<T>`); same applies to `&Box<T>` → `&T`.
- Avoid `Rc`/`Arc` unless the ownership graph is genuinely too complex without them. Clone the handle, not the data; `Arc` only across threads.
- Borrow conflicts: try smaller scope, reordering, split borrows (`split_at_mut`, distinct fields) before cloning.
- `Copy` types: pass by value.
- Return `&str`/slice/`impl Iterator` over owned `Vec`/`String` when caller may not need ownership (app code: owned return is fine if simpler and perf isn't a concern). Same logic for params: accept iterators/slices unless you need ownership.
- `impl Into<T>` params: only for library call-site ergonomics, weigh against signature/codegen bloat; avoid in app code.
- `Cow<'_, T>` for usually-borrow/sometimes-own.
- No allocation in hot loops — hoist out.
- Build strings with `String::with_capacity` + `push_str`/`write!`, not repeated `format!`; but prefer `format!`/`write!` over manual `+` concatenation of 3+ strings or hand-rolled templating.
- Iterator chains over index loops + intermediate `Vec`s; `.collect()` only when ownership needed. But don't force a combinator chain into a `for` loop header or chain non-trivial multi-step logic with side effects — assign to a named variable first, or use a plain `for` loop when it's clearer.
- In-place `&mut` mutation over clone-mutate-reassign.
- Closures: borrow (`|x: &T|`); `move` only if it must outlive scope.
- Struct fields: owned `String`/`Vec<T>` unless `&'a` clearly fits without cascading lifetimes into 3+ signatures.

## Types & Traits
- Newtype over type alias when: distinct semantics, own API surface, future flexibility to change underlying type, or type-safety (avoid mixing up e.g. `Day`/`Month`/`Year`).
- Named-field structs over tuples (exceptions: single-field newtype tuples, trivially local scope).
- Implement known std traits (`FromStr`, `Default`, etc.) instead of bespoke methods with the same purpose; fine to keep both for discoverability.
- `#[derive(...)]` over manual impls whenever derivable.
- Define a trait only for: generic bounds (`T: Trait`), `impl/dyn Trait` boundaries, or extension traits (`~Ext` suffix, owned by the type's team) — not for code organization alone.
- Prefer generics (`T: Trait`/`impl Trait`) over `dyn Trait` in library APIs (avoids vtable indirection, allows inlining); `dyn` ok when binary size matters or trait isn't dyn-compatible.
- `#[non_exhaustive]` on public enums/structs crossing crate/team boundaries, unless the shape is genuinely stable (fixed ontology, boolean-like 2-variant enum) or you commit to fixing breaks via codemod.
- `#[must_use]` on pure functions and functions whose return value signals errors/critical info (skip if return type is already `#[must_use]`, e.g. `Result`); mirror on types representing lazy computation or error values.
- Error types: implement `Copy` when feasible (no owned heap fields).
- Prefer `PartialEq`/`PartialOrd` over `Eq`/`Ord` unless true reflexivity/total-order holds.
- Types likely used as map keys: implement `Hash` + `Eq` (+ `Ord` if there's a natural total order).
- Pair an important `From` impl with an explicit `::new()`/`::from_foo()` constructor.
- All-public-field "options" structs → implement `Default` (enables `..Default::default()`).
- If `len()` exists, implement `is_empty()` too.

## Naming
- No unnecessary abbreviations (exceptions: ubiquitous ones like `IpAddr`).
- Generic params: short, semantically indicative; `T`/`U` fine when unconstrained.
- Lifetimes: descriptive names except trivial local relationships (`'_`, or ≤2 single-char lifetimes for method input/output relations).
- Getters/setters: `foo() -> &T`, `foo_mut() -> &mut T`, `take_foo()` (clear + return old), `set_foo(T)`, `with_foo(closure)`/`with_mut_foo(closure)`, `replace_foo(T) -> T` (swap, return old).

## Module Organization
1. One responsibility per file; split past ~1000–2000 lines or multiple concerns.
2. Prefer small, focused crates too — if a crate can split cleanly, split it.
3. File-per-module (2018+), sparse `mod.rs`/module-root:
   ```
   src/user/mod.rs        // mod decls + re-exports only, no logic/types
   src/user/model.rs
   src/user/repository.rs
   src/user/service.rs
   ```
4. Split by domain concept (`repository.rs`, `validation.rs`), never `structs.rs`/`impls.rs`/`traits.rs` dumps — except shared errors in `error.rs`, shared traits in `traits.rs`.
5. `error.rs` per module: `thiserror` in libs, `anyhow` only at bin boundary — never mixed.
6. `lib.rs`/`main.rs`: module decls, top-level re-exports, wiring only.
7. Visibility: private by default, widen to `pub(crate)` before `pub`. Never widen just to make it compile.
8. No `use super::*;`, no wildcard re-exports (`pub use module::*`), no `#[path]` — import explicitly. (`use super::*` only tolerated inside inline `mod test`.)
9. `use` statements: one module path per `use` block — no nested `::` inside `{}` (`imports_granularity = Module`):
   ```rust
   // good
   use foo::Foo;
   use foo::bar::{Bar, Baz};
   // bad
   use foo::{Foo, bar::Bar};
   ```
10. Import types/traits unqualified (`Regex`, not `regex::Regex`); import free functions by module and call qualified (`mem::transmute()`, not bare `transmute()`). Import traits locally inside the fn body unless used file-wide.
11. Tests: `#[cfg(test)] mod tests` in separate file suffixed `_test.rs`; `tests/` at crate root for integration, one file per surface.
12. Circular module deps → extract shared types into `a_b_common.rs` or a shared crate.

**Anti-patterns (never):** unrelated structs/traits crammed in one file · logic in `mod.rs` · wildcard imports/re-exports · files past ~2000 lines unsplit · duplicated logic instead of a shared function.

## One Type Per File
Each `struct`/`enum` lives in its own file named after the type in `snake_case`. Its `impl` blocks and trait impls stay in the same file.
- `JobSummary` → `src/summary/job_summary.rs`, grouped under a domain dir (`summary/`).
- Callers import from module root: `use crate::summary::JobSummary;`.
- New type = new file + register in `mod.rs`. Never append to an existing type's file.
- Touching a file with 2+ independent public types → split it, behavior unchanged.
- Allowed to share a file: private helpers used by one parent, tiny newtypes/markers (<10 lines), enums used only by one struct, builders (with the type they build).
- Keep visibility unchanged when splitting; file name is the bare snake_case type name, no suffixes.
- Follow the repo's existing `mod.rs` vs `summary.rs`+`summary/` convention — don't mix within a repo.

## Macros
- Preference order: plain functions/types/traits > `macro_rules!` > other codegen > `proc_macro`.
- Avoid metaprogramming unless the readability/tooling cost (IDE support, codemods, dialect fragmentation) is clearly worth it.

## Unsafe Code
- Avoid `unsafe` unless there's no safe way to implement the functionality.
- If required: isolate in a safe abstraction (ideally its own low-dependency crate), document a `# Safety` doc comment on the abstraction, add a `SAFETY:` comment on each `unsafe` block/impl explaining correctness, and justify why safe code wasn't viable (perf claims need benchmarks).

## Other Rust Features
- No unstable features.
- Don't run code before `main()` (no ctor-style static init).
- Mark a fn `const` only if you'll commit to keeping it `const` (removing `const` later is breaking).
- Don't overload operators for non-mathematical "syntax sugar" — keep them to their logical/mathematical meaning.
- Never call `panic::catch_unwind` (unsound under `panic=abort` targets).
- Add context to `assert!` via its format-string arg — explain *why* it should hold or what a failure means, don't just restate the condition:
  ```rust
  assert!(refund > 0, "Refund must be positive, got {refund:?}");
  ```

## Docs
- `///` for items, `//!` for module/crate headers, Markdown syntax.
- Document panics and unsafe invariants; include examples where it meaningfully clarifies usage.
- Skip comments that just restate the signature (`/// Removes an element.` on `remove_element()`); it's fine to `allow` the missing-docs lint there instead of padding.
- Mix doc comments and ordinary `//` comments freely — public contract vs implementation note are different audiences.

## Concurrency
- Never reach inside a poisoned mutex to recover its data.

## Rust Testing
- Run tests with `cargo nextest run`, never `cargo test`. Serially: `--test-threads 1`. Fail fast (default, don't override with `--no-fail-fast`).
- Default command:
  ```sh
  cargo nextest run --test-threads 1 --fail-fast
  ```
- Single test:
  ```sh
  cargo nextest run --test-threads 1 --fail-fast <test_name>
  cargo nextest run --test-threads 1 --fail-fast -E 'test(=<exact_name>)'
  cargo nextest run --test-threads 1 --fail-fast -p <crate>
  ```
- Doctests aren't run by nextest — run separately: `cargo test --doc`.
- On failure: read output, fix root cause, re-run only that test, then re-run full suite once.
- Never skip, `#[ignore]`, delete, or weaken a failing test to get green. Never retry to mask flakiness — report it.
- Don't run tests in background/parallel with other cargo commands (lock contention on `target/`).

## Debug Logging
- Never `println!`/`dbg!` for persistent debug output — use `tracing`. `dbg!` only for throwaway, uncommitted local debugging.
- Required setup once per binary:
  ```rust
  fn main() {
      tracing_subscriber::fmt()
          .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
          .init();
  }
  ```
  No subscriber → `RUST_LOG` does nothing.
- `debug!`/`trace!` for dev-only diagnostics; `info!`/`warn!`/`error!` for prod-relevant events.
- Structured fields, not string concatenation:
  ```rust
  tracing::debug!(?user_id, %email, "checking auth"); // ?Debug, %Display
  ```
- No manual `=====` markers — use `target`/module filtering instead.
- Override `target` for cross-module logical grouping: `tracing::debug!(target: "auth_flow", ?user_id, "checking credentials");`
- Use spans for async/concurrent code (plain logs interleave unpredictably):
  ```rust
  let span = tracing::info_span!("handle_request", request_id = %id);
  let _guard = span.enter();
  ```
- `RUST_LOG` matches on **target** (module path by default), not log text. Scope it — never `RUST_LOG=debug` blanket:
  ```bash
  RUST_LOG=my_crate=debug
  RUST_LOG=my_crate::auth=trace,warn
  RUST_LOG=auth_flow=debug   # matches manual target: override
  ```
- Finding output — one non-interactive pass, no `less`/re-running:
  ```bash
  cargo run 2>&1 | rg "TARGET_1|TARGET_2|TARGET_3"
  cargo run 2>&1 | rg -A3 "TARGET_1|TARGET_2" > filtered.log
  ```
  Always redirect stderr (`2>&1`) — `tracing` output stream depends on subscriber config.
- Anti-patterns: `println!("=====", var)` markers, committed `dbg!` (`#[deny(clippy::dbg_macro)]` in CI), unstructured string-formatted log values (breaks JSON/queryable logging).
