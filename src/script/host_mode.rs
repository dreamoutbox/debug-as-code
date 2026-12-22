/// Controls how `env()` and `secret_env()` handle unset environment variables.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostMode {
    /// Fall back to stub placeholders when unset so `--check` works without runtime secrets.
    #[default]
    Check,
    /// Fail evaluation with `VarsError::MissingEnvVar` when a required variable is unset.
    Live,
}
