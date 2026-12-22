use std::fs;
use std::process::ExitCode;

use anyhow::Context;
use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use dbac::cli::CliArgs;

const EXIT_INFRA_ERROR: u8 = 2;

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let args = CliArgs::parse();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(EXIT_INFRA_ERROR)
        }
    }
}

fn run(args: &CliArgs) -> Result<()> {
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

    Ok(())
}
