use clap::ValueEnum;

/// Output format for session reporting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    /// Human-readable transcript.
    #[default]
    Text,
    /// Structured JSON output for CI.
    Json,
}
