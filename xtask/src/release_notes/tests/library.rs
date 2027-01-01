use super::*;

#[test]
fn a_library_line_marks_the_fragment_and_keeps_the_six_categories() {
    let parsed = parse_fragment(
        "issue-9-library",
        "library:  removed \n\n`iqleb_core::open_au` is no longer\npublic.\n",
    )
    .unwrap();
    assert_eq!(
        parsed,
        library_fragment(
            "ISSUE-9-LIBRARY",
            "Removed",
            "`iqleb_core::open_au` is no longer public."
        )
    );

    let err = parse_fragment("issue-9", "Library: Breaking\n\nSomething.\n").unwrap_err();
    assert!(err.contains("'Breaking'"), "{err}");

    let err = parse_fragment("issue-9", "Library:\n\nSomething.\n").unwrap_err();
    assert!(err.contains("not one of"), "{err}");

    let err = parse_fragment("issue-9", "Library: Added\n\n").unwrap_err();
    assert!(err.contains("no description"), "{err}");
}

#[test]
fn a_first_line_with_neither_key_names_both_in_the_refusal() {
    let err = parse_fragment("issue-9", "Libraries: Added\n\nSomething.\n").unwrap_err();
    assert!(err.contains("`Category: <category>`"), "{err}");
    assert!(err.contains("`Library: <category>`"), "{err}");
}

#[test]
fn library_fragments_render_in_one_section_after_the_categories() {
    let fragments = [
        library_fragment("ISSUE-3", "Removed", "A path is gone."),
        fragment("ISSUE-4", "Security", "A guard."),
        library_fragment("ISSUE-5", "Added", "A new entry point."),
        fragment("ISSUE-6", "Added", "A format."),
        library_fragment("ISSUE-7", "Added", "A re-export."),
    ];
    assert_eq!(
        render_section(&fragments, "0.2.0", "2026-07-26"),
        "## [0.2.0] - 2026-07-26\n\
         \n\
         ### Added\n\
         \n\
         - A format. (ISSUE-6)\n\
         \n\
         ### Security\n\
         \n\
         - A guard. (ISSUE-4)\n\
         \n\
         ### Library (preview)\n\
         \n\
         - Added: A new entry point. (ISSUE-5)\n\
         - Added: A re-export. (ISSUE-7)\n\
         - Removed: A path is gone. (ISSUE-3)\n"
    );
}

#[test]
fn a_release_with_only_library_fragments_has_only_the_library_section() {
    let fragments = [library_fragment("ISSUE-3", "Changed", "A signature.")];
    assert_eq!(
        render_section(&fragments, "0.2.0", "2026-07-26"),
        "## [0.2.0] - 2026-07-26\n\
         \n\
         ### Library (preview)\n\
         \n\
         - Changed: A signature. (ISSUE-3)\n"
    );
}

#[test]
fn the_same_sentence_twice_is_refused_within_one_audience_only() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "issue-1.md", "Category: Added\n\nSame.\n");
    write(
        tmp.path(),
        "issue-1-library.md",
        "Library: Added\n\nSame.\n",
    );
    let fragments = read_fragments(tmp.path()).unwrap();
    assert_eq!(
        fragments.iter().map(|f| f.library).collect::<Vec<_>>(),
        vec![false, true]
    );

    write(tmp.path(), "issue-2.md", "Library: Added\n\nSame.\n");
    let err = read_fragments(tmp.path()).unwrap_err();
    assert!(err.contains("issue-1-library.md"), "{err}");
    assert!(err.contains("issue-2.md"), "{err}");
}
