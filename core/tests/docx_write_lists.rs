use crate::common::packages::zip_part as part;

use iqleb_core::rich_content::{read_docx, read_markdown, write_docx, write_markdown};

const TIGHT: &str = "<w:pStyle w:val=\"IqlebParagraphStyle1\"/>";

fn package(markdown: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("lists.docx");
    let document = read_markdown(markdown).expect("read markdown").document;
    write_docx(&document, &output).expect("write fixture");
    (directory, output)
}

fn paragraphs(markdown: &str) -> Vec<String> {
    let (_directory, output) = package(markdown);
    part(&output, "word/document.xml")
        .split("<w:p>")
        .skip(1)
        .map(str::to_owned)
        .collect()
}

#[test]
fn tight_items_are_tight_and_the_last_has_space_after() {
    let body = paragraphs("intro\n\n- one\n- two\n- three\n\nafter\n");
    assert_eq!(body.len(), 5);
    assert!(!body[0].contains(TIGHT));
    assert!(body[1].contains(TIGHT) && body[2].contains(TIGHT));
    assert!(!body[3].contains("<w:pStyle"));
    assert!(!body[4].contains("<w:pStyle"));
}

#[test]
fn only_the_last_item_of_the_outermost_list_has_space_after() {
    let body = paragraphs("1. a\n   - b\n   - c\n2. d\n   - e\n\nz\n");
    let styled: Vec<bool> = body.iter().map(|p| p.contains(TIGHT)).collect();
    assert_eq!(styled, [true, true, true, true, false, false]);
}

#[test]
fn loose_items_keep_their_space_after() {
    let body = paragraphs("- one\n\n- two\n");
    assert!(body.iter().all(|p| !p.contains("<w:pStyle")));
}

#[test]
fn the_tight_style_is_defined_for_list_items() {
    let (_directory, output) = package("- one\n- two\n");
    let styles = part(&output, "word/styles.xml");
    assert!(styles.contains("<w:name w:val=\"Iqleb tight\"/>"));
}

#[test]
fn list_spacing_does_not_change_the_markdown_read_back() {
    let markdown = "intro\n\n- one\n- two\n  - nested\n- three\n\nafter\n";
    let (_directory, output) = package(markdown);
    let source = read_markdown(markdown).expect("read markdown").document;
    let reopened = read_docx(&output).expect("reopen").document;
    assert_eq!(
        write_markdown(&reopened).expect("markdown").markdown,
        write_markdown(&source).expect("markdown").markdown
    );
}

#[test]
fn text_after_a_nested_block_in_a_tight_item_is_tight() {
    let body = paragraphs("- Run:\n  ```\n  make\n  ```\n  Then read.\n- Done.\n\nafter\n");
    let styled: Vec<bool> = body.iter().map(|p| p.contains(TIGHT)).collect();
    assert_eq!(styled, [true, false, true, false, false]);
}
