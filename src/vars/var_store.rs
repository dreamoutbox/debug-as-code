use std::collections::BTreeMap;
use std::env;

use crate::vars::Redactor;
use crate::vars::VarsError;

/// Injectable environment variable lookup table paired with a shared [`Redactor`].
#[derive(Clone, Debug, Default)]
pub struct VarStore {
    vars: BTreeMap<String, String>,
    redactor: Redactor,
}

impl VarStore {
    /// Snapshots the current process environment into a new store.
    #[must_use]
    pub fn from_process_env() -> Self {
        Self::from_map(env::vars().collect())
    }

    /// Creates a store backed by the provided key-value map.
    #[must_use]
    pub fn from_map(vars: BTreeMap<String, String>) -> Self {
        Self {
            vars,
            redactor: Redactor::new(),
        }
    }

    /// Resolves `name`, falling back to `default` if unset.
    ///
    /// Returns [`VarsError::MissingEnvVar`] when `name` is absent and no default is given.
    pub fn get(&self, name: &str, default: Option<&str>) -> Result<String, VarsError> {
        if let Some(value) = self.vars.get(name) {
            return Ok(value.to_owned());
        }
        if let Some(fallback) = default {
            return Ok(fallback.to_owned());
        }
        Err(VarsError::MissingEnvVar {
            name: name.to_owned(),
        })
    }

    /// Resolves a required secret environment variable and registers its value
    /// in the shared [`Redactor`].
    ///
    /// Returns the real value so scripts can pass it to downstream tools such as `curl`.
    pub fn get_secret(&self, name: &str) -> Result<String, VarsError> {
        let Some(value) = self.vars.get(name) else {
            return Err(VarsError::MissingEnvVar {
                name: name.to_owned(),
            });
        };
        self.redactor.register_secret(value);
        Ok(value.to_owned())
    }

    /// Returns the value of `name` if present without raising an error when unset.
    #[must_use]
    pub fn try_get(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    /// Returns the shared [`Redactor`] associated with this store.
    #[must_use]
    pub fn redactor(&self) -> &Redactor {
        &self.redactor
    }
}
