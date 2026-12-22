//! Background `curl` runner and HTTP readiness polling.

mod curl_handle;
mod curl_response;
mod error;
mod readiness;

#[cfg(test)]
mod curl_handle_test;

pub use curl_handle::CurlHandle;
pub use curl_handle::parse_curl_output;
pub use curl_response::CurlResponse;
pub use error::HttpError;
pub use readiness::wait_http;
pub use readiness::wait_http_interruptible;
