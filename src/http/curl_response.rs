/// Result of a completed `curl` invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurlResponse {
    /// HTTP status code (for example `200`, `401`, `404`).
    pub status: u16,
    /// Response body captured from `curl` stdout.
    pub body: String,
    /// Elapsed wall-clock duration in milliseconds from spawn to exit.
    pub duration_ms: u64,
}
