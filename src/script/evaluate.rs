use std::path::Path;

use starlark::environment::Globals;
use starlark::environment::GlobalsBuilder;
use starlark::environment::LibraryExtension;
use starlark::environment::Module;
use starlark::eval::Evaluator;
use starlark::syntax::AstModule;
use starlark::syntax::Dialect;

use crate::script::BackendKind;
use crate::script::RecordedAction;
use crate::script::ScriptError;
use crate::script::ScriptHost;
use crate::script::StubPrintHandler;
use crate::script::builtins::register_breakpoint_builtins;
use crate::script::builtins::register_env_builtins;
use crate::script::builtins::register_expect_builtins;
use crate::script::builtins::register_http_builtins;
use crate::script::builtins::register_inspect_builtins;
use crate::script::builtins::register_step_builtins;
use crate::script::builtins::register_target_builtins;

/// Parses and evaluates a `.dbac` script against recording stub builtins.
///
/// Validates Starlark syntax and builtin argument rules without launching a debugger.
/// Returns the ordered list of planned actions recorded during evaluation.
///
/// ```
/// use std::path::Path;
/// use dbac::script::check_script;
///
/// let actions = check_script(Path::new("example.dbac"), "run()\n").unwrap();
/// assert_eq!(actions.len(), 1);
/// ```
pub fn check_script(path: &Path, source: &str) -> Result<Vec<RecordedAction>, ScriptError> {
    check_script_with_backend(path, source, None)
}

/// Parses and evaluates a `.dbac` script against recording stub builtins, optionally
/// overriding the backend declared in `target(...)`.
///
/// The backend name written in `target(...)` is still validated even when an override is set.
pub fn check_script_with_backend(
    path: &Path,
    source: &str,
    backend_override: Option<BackendKind>,
) -> Result<Vec<RecordedAction>, ScriptError> {
    let filename = path.display().to_string();
    // Allow top-level `for`/`if` statements so scripts match the documented example style.
    let dialect = Dialect {
        enable_top_level_stmt: true,
        ..Dialect::Standard
    };
    let ast =
        AstModule::parse(&filename, source.to_owned(), &dialect).map_err(map_starlark_error)?;

    let globals = build_stub_globals();
    let host = ScriptHost::new(backend_override);
    let print_handler = StubPrintHandler;

    Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        eval.extra = Some(&host);
        eval.set_print_handler(&print_handler);
        eval.eval_module(ast, &globals)
            .map_err(map_starlark_error)?;
        Ok(())
    })?;

    Ok(host.into_actions())
}

fn build_stub_globals() -> Globals {
    GlobalsBuilder::extended_by(&[LibraryExtension::Print])
        .with(register_env_builtins)
        .with(register_target_builtins)
        .with(register_breakpoint_builtins)
        .with(register_inspect_builtins)
        .with(register_step_builtins)
        .with(register_http_builtins)
        .with(register_expect_builtins)
        .build()
}

fn map_starlark_error(err: starlark::Error) -> ScriptError {
    // `starlark::Error` does not implement `std::error::Error`; convert via `into_anyhow`
    // so the formatted Starlark file:line:col diagnostic is preserved inside `ScriptError`.
    let message = format!("{:#}", err.into_anyhow());
    ScriptError::Evaluation(message)
}
