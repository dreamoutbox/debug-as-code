use std::path::PathBuf;

use clap::Parser;

use crate::cli::BackendOverride;
use crate::cli::OutputFormat;

/// Parsed command-line arguments for `dbac`.
#[derive(Debug, Parser)]
#[command(
    name = "dbac",
    version,
    about = "Run scripted debugging sessions over DAP using Starlark",
    after_help = "For AI agents, please read: dbac --help-ai"
)]
pub struct CliArgs {
    /// Path to the `.dbac` script file to run.
    #[arg(value_name = "SCRIPT", required_unless_present = "help_ai")]
    pub script: Option<PathBuf>,

    /// Print the comprehensive AI agent guide in Markdown and exit.
    #[arg(long)]
    pub help_ai: bool,

    /// Parse and validate the script without launching a debugger.
    #[arg(long)]
    pub check: bool,

    /// Output format for session results.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,

    /// Dump raw DAP traffic (with secrets redacted).
    #[arg(long)]
    pub verbose: bool,

    /// Override the debugger backend declared in the script.
    #[arg(long, value_enum)]
    pub backend: Option<BackendOverride>,
}
