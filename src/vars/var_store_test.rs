use std::collections::BTreeMap;

use crate::vars::VarStore;
use crate::vars::VarsError;

fn sample_store() -> VarStore {
    VarStore::from_map(BTreeMap::from([
        ("BASE_URL".to_owned(), "http://example.test:9000".to_owned()),
        ("API_SECRET".to_owned(), "super-secret-value".to_owned()),
    ]))
}

#[test]
fn get_returns_set_value_over_default() {
    let store = sample_store();
    let value = store
        .get("BASE_URL", Some("http://fallback"))
        .expect("BASE_URL is set");
    assert_eq!(value, "http://example.test:9000");
}

#[test]
fn get_falls_back_to_default_when_unset() {
    let store = sample_store();
    let value = store
        .get("MISSING_WITH_DEFAULT", Some("fallback"))
        .expect("default should be returned");
    assert_eq!(value, "fallback");
}

#[test]
fn get_returns_missing_env_var_error_naming_variable() {
    let store = sample_store();
    let err = store
        .get("REQUIRED_TOKEN", None)
        .expect_err("missing env var without default should fail");
    assert_eq!(
        err,
        VarsError::MissingEnvVar {
            name: "REQUIRED_TOKEN".to_owned()
        }
    );
    assert!(
        err.to_string().contains("REQUIRED_TOKEN"),
        "error message should name variable, got: {err}"
    );
}

#[test]
fn try_get_returns_option_without_error() {
    let store = sample_store();
    assert_eq!(store.try_get("BASE_URL"), Some("http://example.test:9000"));
    assert_eq!(store.try_get("UNSET"), None);
}

#[test]
fn get_secret_returns_real_value_and_registers_for_redaction() {
    let store = sample_store();
    let secret = store.get_secret("API_SECRET").expect("API_SECRET is set");
    assert_eq!(secret, "super-secret-value");
    assert_eq!(
        store.redactor().redact("admin:super-secret-value"),
        "admin:****"
    );
}

#[test]
fn get_secret_returns_missing_error_when_unset() {
    let store = sample_store();
    let err = store
        .get_secret("MISSING_SECRET")
        .expect_err("missing secret should fail");
    assert_eq!(
        err,
        VarsError::MissingEnvVar {
            name: "MISSING_SECRET".to_owned()
        }
    );
}
