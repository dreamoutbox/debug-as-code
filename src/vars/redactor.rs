use std::cmp::Reverse;
use std::sync::Arc;
use std::sync::Mutex;

use crate::dap::RedactorFn;

const SECRET_MASK: &str = "****";

/// Thread-safe registry of secret values that masks occurrences with `****`.
///
/// Cloning a `Redactor` clones only the shared handle, so secrets registered
/// through one handle are immediately masked by every other handle and any
/// [`RedactorFn`] created via [`Redactor::as_dap_redactor`].
#[derive(Clone, Debug, Default)]
pub struct Redactor {
    secrets: Arc<Mutex<Vec<String>>>,
}

impl Redactor {
    /// Creates a new empty secret registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a secret string to be replaced with `****` in future output.
    ///
    /// Empty strings are ignored and duplicate values are stored only once.
    /// Stored values are kept ordered longest-first so longer secrets mask
    /// before shorter overlapping substrings.
    pub fn register_secret(&self, secret: &str) {
        if secret.is_empty() {
            return;
        }
        let Ok(mut secrets) = self.secrets.lock() else {
            // Never recover from a poisoned mutex or silently drop a secret registration.
            panic!("redactor mutex poisoned");
        };
        if secrets.iter().any(|existing| existing == secret) {
            return;
        }
        secrets.push(secret.to_owned());
        secrets.sort_by_key(|item| Reverse(item.len()));
    }

    /// Returns a copy of `input` with all registered secrets replaced by `****`.
    #[must_use]
    pub fn redact(&self, input: &str) -> String {
        let Ok(secrets) = self.secrets.lock() else {
            // Never recover from a poisoned mutex or return unredacted input.
            panic!("redactor mutex poisoned");
        };
        if secrets.is_empty() {
            return input.to_owned();
        }
        let mut masked = input.to_owned();
        for secret in secrets.iter() {
            masked = masked.replace(secret, SECRET_MASK);
        }
        masked
    }

    /// Returns a [`RedactorFn`] suitable for [`crate::dap::DapOptions::redactor`].
    ///
    /// The callback shares this registry, so secrets registered later during
    /// script evaluation are automatically masked in future DAP traffic logs.
    #[must_use]
    pub fn as_dap_redactor(&self) -> RedactorFn {
        // Cloning the Arc handle shares the secret registry across threads.
        let redactor = self.clone();
        Arc::new(move |text: &str| redactor.redact(text))
    }
}
