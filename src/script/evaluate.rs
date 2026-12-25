use std::path::Path;

use starlark::environment::Globals;
use starlark::environment::GlobalsBuilder;
use starlark::environment::LibraryExtension;
use starlark::environment::Module;
use starlark::eval::Evaluator;
use starlark::syntax::AstModule;
use starlark::syntax::Dialect;

use crate::engine::DebugSession;
use crate::script::BackendKind;
use crate::script::EvalOutput;
use crate::script::HostMode;
use crate::script::RecordedAction;
use crate::script::RedactingPrintHandler;
use crate::script::ScriptError;
use crate::script::ScriptHost;
use crate::script::builtins::register_breakpoint_builtins;
use crate::script::builtins::register_env_builtins;
use crate::script::builtins::register_expect_builtins;
use crate::script::builtins::register_frame_builtins;
use crate::script::builtins::register_http_builtins;
use crate::script::builtins::register_inspect_builtins;
use crate::script::builtins::register_shell_builtins;
use crate::script::builtins::register_step_builtins;
use crate::script::builtins::register_target_builtins;
use crate::vars::VarStore;

/// Parses and evaluates a `.dbac` script against recording stub builtins.
///
/// Validates Starlark syntax and builtin argument rules without launching a debugger.
/// Unset environment variables fall back to stub placeholders in check mode.
///
/// ```
/// use std::path::Path;
/// use dbac::script::check_script;
///
/// let actions = check_script(Path::new("example.dbac"), "start()\n").unwrap();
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
    check_script_with_vars(path, source, backend_override, VarStore::from_process_env())
}

/// Parses and evaluates a `.dbac` script in check mode using an explicit [`VarStore`].
///
/// Environment variables that are set in `vars` resolve to their real values (and secrets
/// are registered in `vars.redactor()`); unset variables fall back to stub placeholders.
pub fn check_script_with_vars(
    path: &Path,
    source: &str,
    backend_override: Option<BackendKind>,
    vars: VarStore,
) -> Result<Vec<RecordedAction>, ScriptError> {
    // Cloning the handle shares the secret registry populated during evaluation.
    let print_handler = RedactingPrintHandler::for_tracing(vars.redactor().clone());
    let (actions, _) = evaluate_script(
        path,
        source,
        backend_override,
        vars,
        HostMode::Check,
        print_handler,
    )?;
    Ok(actions)
}

/// Evaluates a `.dbac` script in live (strict) mode using the provided [`VarStore`].
///
/// Missing required `env()` or `secret_env()` variables fail evaluation with a
/// [`ScriptError`] preserving the Starlark `file:line:col` location.
/// Captured `print()` output is masked using `vars.redactor()`.
pub fn eval_with_vars(
    path: &Path,
    source: &str,
    vars: VarStore,
    backend_override: Option<BackendKind>,
) -> Result<EvalOutput, ScriptError> {
    // Cloning the handle shares the secret registry populated during evaluation.
    let print_handler = RedactingPrintHandler::capturing(vars.redactor().clone());
    let (actions, printed) = evaluate_script(
        path,
        source,
        backend_override,
        vars,
        HostMode::Live,
        print_handler,
    )?;
    Ok(EvalOutput { actions, printed })
}

/// Executes a `.dbac` script in live mode against a real [`DebugSession`].
///
/// Debugger builtins delegate directly to `session`, and `print()` output is redacted
/// and forwarded to the session reporter as the script executes.
pub fn run_script(
    path: &Path,
    source: &str,
    vars: VarStore,
    backend_override: Option<BackendKind>,
    session: DebugSession,
) -> Result<EvalOutput, ScriptError> {
    let ast = parse_script(path, source)?;
    let globals = build_stub_globals();
    // Cloning the handle shares the secret registry populated during evaluation.
    let redactor = vars.redactor().clone();
    let host = ScriptHost::with_session(backend_override, vars, session);
    let print_handler = RedactingPrintHandler::for_session(redactor, &host);

    if let Err(err) = eval_ast(ast, &globals, &host, &print_handler) {
        let saw_infra = host.saw_infra_error();
        host.fail_and_finish();
        let wrapped = if saw_infra {
            ScriptError::Infra(err.to_string())
        } else {
            err
        };
        return Err(wrapped);
    }
    let printed = print_handler.into_captured();
    let actions = host.finish();
    Ok(EvalOutput { actions, printed })
}

fn evaluate_script(
    path: &Path,
    source: &str,
    backend_override: Option<BackendKind>,
    vars: VarStore,
    mode: HostMode,
    print_handler: RedactingPrintHandler<'_>,
) -> Result<(Vec<RecordedAction>, Vec<String>), ScriptError> {
    let ast = parse_script(path, source)?;
    let globals = build_stub_globals();
    let host = ScriptHost::new(backend_override, vars, mode);

    eval_ast(ast, &globals, &host, &print_handler)?;
    Ok((host.finish(), print_handler.into_captured()))
}

fn parse_script(path: &Path, source: &str) -> Result<AstModule, ScriptError> {
    let filename = path.display().to_string();
    // Allow top-level `for`/`if` statements so scripts match the documented example style.
    let dialect = Dialect {
        enable_top_level_stmt: true,
        ..Dialect::Standard
    };
    AstModule::parse(&filename, source.to_owned(), &dialect).map_err(map_starlark_error)
}

fn eval_ast(
    ast: AstModule,
    globals: &Globals,
    host: &ScriptHost,
    print_handler: &RedactingPrintHandler<'_>,
) -> Result<(), ScriptError> {
    Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        eval.extra = Some(host);
        eval.set_print_handler(print_handler);
        eval.eval_module(ast, globals).map_err(map_starlark_error)?;
        Ok::<(), ScriptError>(())
    })
}

fn build_stub_globals() -> Globals {
    GlobalsBuilder::extended_by(&[LibraryExtension::Print])
        .with(register_env_builtins)
        .with(register_target_builtins)
        .with(register_breakpoint_builtins)
        .with(register_inspect_builtins)
        .with(register_frame_builtins)
        .with(register_step_builtins)
        .with(register_http_builtins)
        .with(register_shell_builtins)
        .with(register_expect_builtins)
        .build()
}

fn map_starlark_error(err: starlark::Error) -> ScriptError {
    // `starlark::Error` does not implement `std::error::Error`; convert via `into_anyhow`
    // so the formatted Starlark file:line:col diagnostic is preserved inside `ScriptError`.
    let message = format!("{:#}", err.into_anyhow());
    ScriptError::Evaluation(message)
}
