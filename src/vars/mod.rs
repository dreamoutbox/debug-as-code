//! Environment variable resolution, secret registry, and redaction.

mod error;
mod redactor;
mod var_store;

#[cfg(test)]
mod redactor_test;
#[cfg(test)]
mod var_store_test;

pub use error::VarsError;
pub use redactor::Redactor;
pub use var_store::VarStore;
