use iqleb_core::rich_content::HeadingLevel;

use super::support::{fixture, heading_lines, markdown, outline};

#[test]
fn larger_sizes_become_levels_one_to_three_and_a_fourth_size_stays_text() {
    let markdown = markdown(&fixture("size-headings.pdf"));

    assert_eq!(
        heading_lines(&markdown),
        ["# Annual Report", "## Results", "### Regional Notes"]
    );
    assert!(markdown.contains("\nFourth Size Line\n"), "{markdown}");
}

#[test]
fn sentence_ends_wrapped_lines_long_lines_and_bold_alone_stay_paragraphs() {
    let markdown = markdown(&fixture("size-headings.pdf"));

    for kept in [
        "This large line ends a sentence.",
        "A wrapped heading that runs onto",
        "a second line",
        "Bold Same Size",
    ] {
        assert!(
            markdown.contains(&format!("\n{kept}\n")),
            "{kept}: {markdown}"
        );
    }
}

#[test]
fn the_size_heuristic_reaches_the_model_with_levels() {
    let outline = outline(&fixture("size-headings.pdf"));

    assert_eq!(
        outline.headings,
        [
            (HeadingLevel::Level1, "Annual Report".to_owned()),
            (HeadingLevel::Level2, "Results".to_owned()),
            (HeadingLevel::Level3, "Regional Notes".to_owned())
        ]
    );
    assert!(outline.items.is_empty());
}
