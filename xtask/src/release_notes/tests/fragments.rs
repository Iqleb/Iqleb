use super::*;

#[test]
fn parses_a_fragment_into_id_category_and_one_line_of_prose() {
    let parsed = parse_fragment(
        "mnt-4",
        "Category: Added\n\nReads gzip-compressed CSV directly,\nso `data.csv.gz` converts\nwithout unpacking it first.\n",
    )
    .unwrap();
    assert_eq!(
        parsed,
        fragment(
            "MNT-4",
            "Added",
            "Reads gzip-compressed CSV directly, so `data.csv.gz` converts without unpacking it first."
        )
    );
}

#[test]
fn category_spelling_is_canonicalized_and_leading_blank_lines_are_ignored() {
    let parsed = parse_fragment(
        "sec-1",
        "\n\ncategory:  SECURITY \n\nCaps a decompression ratio.",
    )
    .unwrap();
    assert_eq!(parsed.category, "Security");
    assert_eq!(parsed.description, "Caps a decompression ratio.");
}

#[test]
fn malformed_fragments_are_rejected_with_the_file_name_in_the_message() {
    let err = parse_fragment("ftr-9", "   \n\n").unwrap_err();
    assert!(err.contains("ftr-9.md is empty"), "{err}");

    let err = parse_fragment("ftr-9", "Adds a thing.\n").unwrap_err();
    assert!(err.contains("must start with a `Category:"), "{err}");

    let err = parse_fragment("ftr-9", "Category: Improved\n\nSomething.\n").unwrap_err();
    assert!(err.contains("'Improved'"), "{err}");
    assert!(
        err.contains("Added, Changed, Deprecated, Removed, Fixed, Security"),
        "{err}"
    );

    let err = parse_fragment("ftr-9", "Category: Fixed\n\n\n").unwrap_err();
    assert!(err.contains("no description"), "{err}");
}

#[test]
fn a_malformed_fragment_fails_the_whole_assembly_rather_than_being_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "mnt-4.md", "Category: Added\n\nA changelog.\n");
    write(tmp.path(), "sec-1.md", "Category: Bogus\n\nA guard.\n");
    let err = read_fragments(tmp.path()).unwrap_err();
    assert!(err.contains("sec-1.md"), "{err}");
}

#[test]
fn categories_print_in_keep_a_changelog_order_not_alphabetical_order() {
    let fragments = [
        fragment("A-1", "Security", "Security entry."),
        fragment("A-2", "Added", "Added entry."),
        fragment("A-3", "Fixed", "Fixed entry."),
        fragment("A-4", "Changed", "Changed entry."),
    ];
    let section = render_section(&fragments, "0.2.0", "2026-07-26");
    let headings: Vec<&str> = section.lines().filter(|l| l.starts_with("### ")).collect();
    assert_eq!(
        headings,
        vec!["### Added", "### Changed", "### Fixed", "### Security"]
    );
    assert!(
        section.starts_with("## [0.2.0] - 2026-07-26\n"),
        "{section}"
    );
}

#[test]
fn issue_and_legacy_fragments_sort_numerically_within_a_category() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "sec-10.md", "Category: Added\n\nTen.\n");
    write(tmp.path(), "mnt-4.md", "Category: Added\n\nFour.\n");
    write(tmp.path(), "sec-2.md", "Category: Added\n\nTwo.\n");
    write(tmp.path(), "fnd-1.md", "Category: Added\n\nOne.\n");
    write(tmp.path(), "issue-10.md", "Category: Added\n\nIssue ten.\n");
    write(tmp.path(), "issue-2.md", "Category: Added\n\nIssue two.\n");

    let fragments = read_fragments(tmp.path()).unwrap();
    let ids: Vec<&str> = fragments.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["FND-1", "ISSUE-2", "ISSUE-10", "MNT-4", "SEC-2", "SEC-10"]
    );

    let section = render_section(&fragments, "0.2.0", "2026-07-26");
    assert_eq!(
        section,
        "## [0.2.0] - 2026-07-26\n\
         \n\
         ### Added\n\
         \n\
         - One. (FND-1)\n\
         - Issue two. (ISSUE-2)\n\
         - Issue ten. (ISSUE-10)\n\
         - Four. (MNT-4)\n\
         - Two. (SEC-2)\n\
         - Ten. (SEC-10)\n"
    );
}

#[test]
fn an_empty_fragment_directory_yields_a_section_that_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let fragments = read_fragments(tmp.path()).unwrap();
    assert!(fragments.is_empty());
    assert_eq!(
        render_section(&fragments, "0.1.1", "2026-07-26"),
        "## [0.1.1] - 2026-07-26\n\n_No user-facing changes._\n"
    );
}

#[test]
fn a_directory_holding_only_the_readme_counts_as_empty() {
    let tmp = tempfile::tempdir().unwrap();
    write(
        tmp.path(),
        "README.md",
        "# Changelog fragments\n\nNot a fragment.\n",
    );
    write(
        tmp.path(),
        "notes.txt",
        "Category: Added\n\nNot markdown.\n",
    );
    std::fs::create_dir(tmp.path().join("subdir")).unwrap();
    assert!(read_fragments(tmp.path()).unwrap().is_empty());
}

#[test]
fn a_missing_fragment_directory_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let err = read_fragments(&tmp.path().join("nope")).unwrap_err();
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn sort_key_compares_digit_runs_numerically() {
    assert!(sort_key("SEC-2") < sort_key("SEC-10"));
    assert!(sort_key("MNT-4") < sort_key("SEC-1"));
    assert_eq!(sort_key("sec-1"), sort_key("SEC-1"), "IDs are case-folded");
}

#[test]
fn two_fragments_with_the_same_description_fail_the_assembly() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "issue-1.md", "Category: Fixed\n\nSame entry.\n");
    write(
        tmp.path(),
        "issue-2.md",
        "Category: Fixed\n\nSame\nentry.\n",
    );
    let err = read_fragments(tmp.path()).unwrap_err();
    assert!(err.contains("issue-1.md"), "{err}");
    assert!(err.contains("issue-2.md"), "{err}");
    assert!(err.contains("same description"), "{err}");
}

#[test]
fn the_same_description_under_different_categories_is_not_a_duplicate() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "issue-1.md", "Category: Fixed\n\nSame entry.\n");
    write(
        tmp.path(),
        "issue-2.md",
        "Category: Changed\n\nSame entry.\n",
    );
    assert_eq!(read_fragments(tmp.path()).unwrap().len(), 2);
}
