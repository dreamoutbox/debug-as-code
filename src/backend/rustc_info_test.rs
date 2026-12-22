use crate::backend::rustc_info;

#[test]
fn parses_commit_hash_from_rustc_verbose_version() {
    let output = "\
rustc 1.100.1 (20ddd0171 2026-11-25)
binary: rustc
commit-hash: 20ddd01716a87c0fcf06ae4752d85a4abc15bcdf
commit-date: 2026-11-25
host: x86_64-unknown-linux-gnu
";
    assert_eq!(
        rustc_info::parse_commit_hash(output),
        Some("20ddd01716a87c0fcf06ae4752d85a4abc15bcdf".to_owned())
    );
}

#[test]
fn returns_none_when_commit_hash_missing_or_empty() {
    assert_eq!(rustc_info::parse_commit_hash("rustc 1.100.1\n"), None);
    assert_eq!(rustc_info::parse_commit_hash("commit-hash:   \n"), None);
}
