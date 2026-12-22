use thiserror::Error;

/// Errors produced while resolving environment variables.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum VarsError {
    /// A required environment variable was not set and had no default.
    #[error("missing environment variable '{name}'")]
    MissingEnvVar { name: String },
}
