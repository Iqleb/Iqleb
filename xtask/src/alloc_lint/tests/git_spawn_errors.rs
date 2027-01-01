use super::*;

#[test]
fn a_git_that_cannot_start_in_the_base_allowlist_lookup_reports_its_os_error() {
    let program = tempfile::tempdir().unwrap();
    let git = program.path().to_str().unwrap();
    let error = base_allowlist_with(program.path(), git).unwrap_err();
    assert!(error.contains("os error"), "{error}");
    assert!(error.contains(git), "{error}");
}

#[test]
fn a_checkout_without_a_merge_base_still_has_no_base_allowlist() {
    let checkout = tempfile::tempdir().unwrap();
    assert_eq!(base_allowlist_with(checkout.path(), "git"), Ok(None));
}
