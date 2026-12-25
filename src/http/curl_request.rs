use std::collections::BTreeMap;
use std::path::Path;

use crate::backend::rustc_info;
use crate::http::CurlBody;

/// Structured HTTP request descriptor lowered into `curl` CLI arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurlRequest {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<CurlBody>,
    pub auth: Option<String>,
}

impl CurlRequest {
    /// Converts this request into a `curl` argument list, resolving relative file paths
    /// against `script_dir`.
    #[must_use]
    pub fn to_curl_args(&self, script_dir: &Path) -> Vec<String> {
        let mut args = vec!["-X".to_owned(), self.method.clone()];

        for (key, value) in &self.headers {
            args.push("-H".to_owned());
            args.push(format!("{key}: {value}"));
        }

        if let Some(auth) = self.auth.as_deref() {
            args.push("-u".to_owned());
            args.push(auth.to_owned());
        }

        if let Some(body) = self.body.as_ref() {
            append_body_args(&mut args, &self.headers, body, script_dir);
        }

        args.push(self.url.clone());
        args
    }
}

fn append_body_args(
    args: &mut Vec<String>,
    headers: &BTreeMap<String, String>,
    body: &CurlBody,
    script_dir: &Path,
) {
    match body {
        CurlBody::Json(json) => {
            if !has_content_type_header(headers) {
                args.push("-H".to_owned());
                args.push("Content-Type: application/json".to_owned());
            }
            args.push("--data-raw".to_owned());
            args.push(json.clone());
        }
        CurlBody::Text(text) => {
            args.push("--data-raw".to_owned());
            args.push(text.clone());
        }
        CurlBody::Files(entries) => {
            for (idx, entry) in entries.iter().enumerate() {
                args.push("-F".to_owned());
                args.push(format_file_arg(entry, idx + 1, script_dir));
            }
        }
    }
}

fn has_content_type_header(headers: &BTreeMap<String, String>) -> bool {
    headers
        .keys()
        .any(|key| key.eq_ignore_ascii_case("content-type"))
}

fn format_file_arg(entry: &str, index: usize, script_dir: &Path) -> String {
    if let Some((field, rhs)) = entry.split_once('=') {
        let Some(after_at) = rhs.strip_prefix('@') else {
            return entry.to_owned();
        };
        let (path_part, suffix) = split_curl_form_suffix(after_at);
        let resolved = rustc_info::resolve_path(script_dir, path_part);
        return format!("{field}=@{}{suffix}", resolved.to_string_lossy());
    }

    let raw_path = entry.strip_prefix('@').unwrap_or(entry);
    let (path_part, suffix) = split_curl_form_suffix(raw_path);
    let resolved = rustc_info::resolve_path(script_dir, path_part);
    format!("file{index}=@{}{suffix}", resolved.to_string_lossy())
}

fn split_curl_form_suffix(value: &str) -> (&str, &str) {
    match value.find(';') {
        Some(pos) => (&value[..pos], &value[pos..]),
        None => (value, ""),
    }
}
