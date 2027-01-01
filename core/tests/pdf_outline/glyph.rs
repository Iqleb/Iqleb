use super::support::{fixture, markdown, outline};

#[test]
fn bullets_and_ordinals_become_nested_list_items() {
    let outline = outline(&fixture("glyph-lists.pdf"));

    assert_eq!(
        outline.items,
        [
            (0, "alpha".to_owned()),
            (0, "beta".to_owned()),
            (1, "gamma nested".to_owned()),
            (0, "delta".to_owned()),
            (0, "one".to_owned()),
            (0, "two".to_owned()),
            (0, "three".to_owned())
        ]
    );
    assert!(outline.headings.is_empty());
}

#[test]
fn lists_reach_markdown_and_a_lone_marker_line_stays_text() {
    let markdown = markdown(&fixture("glyph-lists.pdf"));

    assert!(
        markdown.contains("- alpha\n\n- beta\n\n  - gamma nested\n\n- delta\n"),
        "{markdown}"
    );
    assert!(
        markdown.contains("1. one\n\n2. two\n\n3. three\n"),
        "{markdown}"
    );
    assert!(markdown.contains("\n\\- stray\n"), "{markdown}");
}
