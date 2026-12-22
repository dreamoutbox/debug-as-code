use std::fs;
use std::process::ExitCode;

use anyhow::Context;
use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use dbac::cli::BackendOverride;
use dbac::cli::CliArgs;
use dbac::script::BackendKind;
use dbac::script::check_script_with_backend;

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

    if args.check {
        let backend_override = args.backend.map(backend_from_override);
        return match check_script_with_backend(&args.script, &source, backend_override) {
            Ok(actions) => {
                for action in actions {
                    println!("{action}");
                }
                Ok(ExitCode::SUCCESS)
            }
            Err(err) => {
                eprintln!("{err}");
                Ok(ExitCode::from(EXIT_SCRIPT_ERROR))
            }
        };
    }

    Ok(ExitCode::SUCCESS)
}

const fn backend_from_override(override_kind: BackendOverride) -> BackendKind {
    match override_kind {
        BackendOverride::Lldb => BackendKind::Lldb,
        BackendOverride::Gdb => BackendKind::Gdb,
    }
}
