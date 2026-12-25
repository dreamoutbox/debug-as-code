/// Request body payload variant for [`crate::http::CurlRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CurlBody {
    /// Pre-serialized JSON payload (adds `Content-Type: application/json` unless overridden).
    Json(String),
    /// Literal raw text payload passed via `--data-raw` (safe for leading `@`).
    Text(String),
    /// Multipart form file entries passed via `-F`.
    Files(Vec<String>),
}
