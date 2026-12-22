use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use anyhow::Context;
use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use dbac::cli::BackendOverride;
use dbac::cli::CliArgs;
use dbac::cli::OutputFormat;
use dbac::engine::DebugSession;
use dbac::report::JsonReporter;
use dbac::report::ReportEvent;
use dbac::report::Reporter;
use dbac::report::TextReporter;
use dbac::script::BackendKind;
use dbac::script::ScriptError;
use dbac::script::check_script_with_vars;
use dbac::script::run_script;
use dbac::vars::Redactor;
use dbac::vars::VarStore;

const EXIT_SCRIPT_ERROR: u8 = 1;
const EXIT_INFRA_ERROR: u8 = 2;
const AI_GUIDE: &str = include_str!("../docs/ai-guide.md");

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
    if args.help_ai {
        print!("{AI_GUIDE}");
        return Ok(ExitCode::SUCCESS);
    }

    let script_path = args
        .script
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing script path"))?;

    let source = fs::read_to_string(script_path)
        .with_context(|| format!("failed to read script '{}'", script_path.display()))?;

    tracing::debug!(
        script = %script_path.display(),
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
        return run_check(
            args,
            script_path,
            &source,
            backend_override,
            vars,
            &redactor,
        );
    }

    let interrupted = Arc::new(AtomicBool::new(false));
    let signal_flag = Arc::clone(&interrupted);
    if let Err(err) = ctrlc::set_handler(move || {
        signal_flag.store(true, Ordering::SeqCst);
    }) {
        tracing::warn!(%err, "failed to install Ctrl-C handler");
    }

    let script_dir = script_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let reporter = build_reporter(args.format, redactor.clone());
    let session = DebugSession::new(
        script_dir,
        backend_override,
        redactor.clone(),
        reporter,
        args.verbose,
    )
    .with_interrupted_flag(Arc::clone(&interrupted));

    let result = run_script(script_path, &source, vars, backend_override, session);
    if interrupted.load(Ordering::SeqCst) {
        eprintln!("interrupted by Ctrl-C");
        return Ok(ExitCode::from(EXIT_INFRA_ERROR));
    }

    match result {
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

fn run_check(
    args: &CliArgs,
    script_path: &Path,
    source: &str,
    backend_override: Option<BackendKind>,
    vars: VarStore,
    redactor: &Redactor,
) -> Result<ExitCode> {
    match check_script_with_vars(script_path, source, backend_override, vars) {
        Ok(actions) => {
            match args.format {
                OutputFormat::Text => {
                    for action in actions {
                        let masked = redactor.redact(&action.to_string());
                        println!("{masked}");
                    }
                }
                OutputFormat::Json => {
                    let mut reporter = JsonReporter::stdout(redactor.clone());
                    for action in actions {
                        reporter.emit_event(&ReportEvent::Action {
                            action: action.to_string(),
                        });
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(err) => {
            let masked = redactor.redact(&err.to_string());
            eprintln!("{masked}");
            Ok(ExitCode::from(EXIT_SCRIPT_ERROR))
        }
    }
}

fn build_reporter(format: OutputFormat, redactor: Redactor) -> Box<dyn Reporter> {
    match format {
        OutputFormat::Text => Box::new(TextReporter::stdout(redactor)),
        OutputFormat::Json => Box::new(JsonReporter::stdout(redactor)),
    }
}

const fn backend_from_override(override_kind: BackendOverride) -> BackendKind {
    match override_kind {
        BackendOverride::Lldb => BackendKind::Lldb,
        BackendOverride::Gdb => BackendKind::Gdb,
    }
}
