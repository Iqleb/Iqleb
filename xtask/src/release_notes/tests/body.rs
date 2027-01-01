use super::super::body::{release_body, within_limit};
use super::*;

#[test]
fn the_body_counts_each_heading_of_the_section_and_repeats_no_entry() {
    let section = render_section(
        &[
            fragment("ISSUE-1", "Added", "A reader."),
            fragment("ISSUE-2", "Fixed", "A crash."),
            fragment("ISSUE-3", "Fixed", "A hang."),
            library_fragment("ISSUE-4", "Removed", "A function."),
        ],
        "0.2.0",
        "2026-12-22",
    );
    let body = release_body(&section, "0.2.0", true, true).unwrap();
    assert!(
        body.contains("\n- Added: 1\n- Fixed: 2\n- Library (preview): 1\n"),
        "{body}"
    );
    assert!(!body.contains("A crash."));
}

#[test]
fn a_body_over_the_github_limit_is_refused_with_its_length() {
    assert!(within_limit("é".repeat(125_000)).is_ok());
    let error = within_limit("x".repeat(125_001)).unwrap_err();
    assert!(error.contains("125001"), "{error}");
}
