use std::fs;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use dbac::cli::BackendOverride;
use dbac::cli::CliArgs;
use dbac::engine::DebugSession;
use dbac::report::TextReporter;
use dbac::script::BackendKind;
use dbac::script::ScriptError;
use dbac::script::check_script_with_vars;
use dbac::script::run_script;
use dbac::vars::VarStore;

const EXIT_SCRIPT_ERROR: u8 = 1;
const EXIT_INFRA_ERROR: u8 = 2;

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = CliArgs::parse();
    match run(&args) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(EXIT_INFRA_ERROR)
        }
    }
}

fn run(args: &CliArgs) -> Result<ExitCode> {
    let source = fs::read_to_string(&args.script)
        .with_context(|| format!("failed to read script '{}'", args.script.display()))?;

    tracing::debug!(
        script = %args.script.display(),
        bytes = source.len(),
        check = args.check,
        verbose = args.verbose,
        format = ?args.format,
        backend = ?args.backend,
        "loaded script"
    );

    let backend_override = args.backend.map(backend_from_override);
    let vars = VarStore::from_process_env();
    // Cloning the handle shares the secret registry populated during evaluation.
    let redactor = vars.redactor().clone();

    if args.check {
        return match check_script_with_vars(&args.script, &source, backend_override, vars) {
            Ok(actions) => {
                for action in actions {
                    let masked = redactor.redact(&action.to_string());
                    println!("{masked}");
                }
                Ok(ExitCode::SUCCESS)
            }
            Err(err) => {
                let masked = redactor.redact(&err.to_string());
                eprintln!("{masked}");
                Ok(ExitCode::from(EXIT_SCRIPT_ERROR))
            }
        };
    }

    let script_dir = args
        .script
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let reporter = Box::new(TextReporter::stdout(redactor.clone()));
    let session = DebugSession::new(
        script_dir,
        backend_override,
        redactor.clone(),
        reporter,
        args.verbose,
    );

    match run_script(&args.script, &source, vars, backend_override, session) {
        Ok(_) => Ok(ExitCode::SUCCESS),
        Err(ScriptError::Infra(message)) => {
            let masked = redactor.redact(&message);
            eprintln!("{masked}");
            Ok(ExitCode::from(EXIT_INFRA_ERROR))
        }
        Err(err) => {
            let masked = redactor.redact(&err.to_string());
            eprintln!("{masked}");
            Ok(ExitCode::from(EXIT_SCRIPT_ERROR))
        }
    }
}

const fn backend_from_override(override_kind: BackendOverride) -> BackendKind {
    match override_kind {
        BackendOverride::Lldb => BackendKind::Lldb,
        BackendOverride::Gdb => BackendKind::Gdb,
    }
}
