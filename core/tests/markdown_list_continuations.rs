use crate::common::packages::zip_part;

use iqleb_core::rich_content::{read_docx, read_markdown, write_docx, write_markdown};

pub(super) fn through_docx(markdown: &str) -> (String, String) {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("continuations.docx");
    let document = read_markdown(markdown).expect("read markdown").document;
    write_docx(&document, &output).expect("write docx");
    let xml = zip_part(&output, "word/document.xml");
    let reopened = read_docx(&output).expect("reopen").document;
    (xml, write_markdown(&reopened).expect("markdown").markdown)
}

#[test]
fn a_second_paragraph_of_an_item_is_indented_and_read_back_into_its_item() {
    let (xml, markdown) = through_docx("- a\n\n  second\n- b\n");
    assert!(xml.contains("<w:ind w:left=\"720\"/>"));
    assert_eq!(markdown, "- a\n\n  second\n\n- b\n");
}

#[test]
fn a_fenced_code_block_of_an_item_keeps_its_item() {
    let (xml, markdown) = through_docx("- a\n\n  ```\n  one\n  two\n  ```\n\n- b\n");
    assert!(xml.contains("<w:ind w:left=\"720\"/>"));
    assert_eq!(markdown, "- a\n\n  ```\n  one\n  two\n  ```\n\n- b\n");
}

#[test]
fn a_table_after_a_continuation_paragraph_stays_under_its_item() {
    let source = "- a\n\n  more text\n\n  | h |\n  | --- |\n  | c |\n\n- b\n";
    let (xml, markdown) = through_docx(source);
    assert!(xml.contains("<w:tblInd w:w=\"720\" w:type=\"dxa\"/>"));
    assert_eq!(markdown, source);
}

#[test]
fn a_table_after_a_fenced_code_block_stays_under_its_item() {
    let source = "- a\n\n  ```\n  one\n  two\n  ```\n\n  | h |\n  | --- |\n  | c |\n\n- b\n";
    let (_, markdown) = through_docx(source);
    assert_eq!(markdown, source);
}

#[test]
fn a_continuation_paragraph_of_a_nested_item_keeps_its_depth() {
    let (xml, markdown) = through_docx("- a\n  - b\n\n    second\n\n  - c\n");
    assert!(xml.contains("<w:ind w:left=\"1440\"/>"));
    assert_eq!(markdown, "- a\n\n  - b\n\n    second\n\n  - c\n");
}

#[test]
fn a_continuation_paragraph_of_a_numbered_item_keeps_the_numbering() {
    let (_, markdown) = through_docx("1. a\n\n   second\n\n2. b\n");
    assert_eq!(markdown, "1. a\n\n   second\n\n2. b\n");
}

#[test]
fn a_paragraph_after_a_list_stays_flush_and_ends_the_list() {
    let (xml, markdown) = through_docx("- a\n\nsecond\n\n- b\n");
    assert!(!xml.contains("<w:ind "));
    assert_eq!(markdown, "- a\n\nsecond\n\n- b\n");
}
