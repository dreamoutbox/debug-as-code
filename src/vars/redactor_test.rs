use crate::vars::Redactor;

#[test]
fn empty_redactor_returns_input_unchanged() {
    let redactor = Redactor::new();
    assert_eq!(redactor.redact("hello world"), "hello world");
}

#[test]
fn ignores_empty_secrets() {
    let redactor = Redactor::new();
    redactor.register_secret("");
    assert_eq!(redactor.redact("abc"), "abc");
}

#[test]
fn deduplicates_identical_secrets() {
    let redactor = Redactor::new();
    redactor.register_secret("token-123");
    redactor.register_secret("token-123");
    assert_eq!(
        redactor.redact("auth=token-123&next=token-123"),
        "auth=****&next=****"
    );
}

#[test]
fn masks_secret_inside_concatenated_string() {
    let redactor = Redactor::new();
    redactor.register_secret("s3cr3t");
    assert_eq!(redactor.redact("admin:s3cr3t"), "admin:****");
}

#[test]
fn masks_longest_secret_first_when_overlapping() {
    let redactor = Redactor::new();
    redactor.register_secret("abc");
    redactor.register_secret("abcdef");
    assert_eq!(redactor.redact("abcdef"), "****");
    assert_eq!(redactor.redact("abc and abcdef"), "**** and ****");
}

#[test]
fn cloned_handle_and_dap_callback_share_registry() {
    let redactor = Redactor::new();
    let handle_clone = redactor.clone();
    let dap_redactor = redactor.as_dap_redactor();

    handle_clone.register_secret("late-secret");
    assert_eq!(dap_redactor("payload=late-secret"), "payload=****");
    assert_eq!(redactor.redact("payload=late-secret"), "payload=****");
}
