use crate::common::options::options_for;
use crate::common::{convert_to, inspect, write_file};
use iqleb_core::{convert_to_writer, OutputFormat};

fn markdown_of(content: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", content);
    std::fs::read_to_string(convert_to(&input, OutputFormat::Markdown)).unwrap()
}

fn paragraphs(markdown: &str) -> Vec<String> {
    markdown
        .trim_end()
        .split("\n\n")
        .map(str::to_owned)
        .collect()
}

#[test]
fn consecutive_lines_form_one_paragraph() {
    let found = paragraphs(&markdown_of("first line\nsecond line\nthird line\n"));

    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("first line"), "{found:?}");
    assert!(found[0].contains("third line"), "{found:?}");
}

#[test]
fn a_blank_line_separates_paragraphs() {
    let found = paragraphs(&markdown_of("one\ntwo\n\nthree\nfour\n"));

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("two") && !found[0].contains("three"));
    assert!(found[1].contains("three") && found[1].contains("four"));
}

#[test]
fn several_and_whitespace_only_blank_lines_are_one_boundary() {
    let found = paragraphs(&markdown_of("a\nb\n\n\n  \t\n\nc\n   \nd\ne"));

    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0].contains('b') && found[2].contains('e'),
        "{found:?}"
    );
}

#[test]
fn crlf_and_cr_line_breaks_group_like_lf() {
    for content in ["a\r\nb\r\n\r\nc\r\n", "a\rb\r\rc\r"] {
        let found = paragraphs(&markdown_of(content));

        assert_eq!(found.len(), 2, "{content:?}: {found:?}");
        assert!(found[0].contains('a') && found[0].contains('b'));
    }
}

#[test]
fn a_last_line_without_a_newline_joins_its_paragraph() {
    let found = paragraphs(&markdown_of("one\n\ntwo\nthree"));

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[1].contains("two") && found[1].contains("three"));
}

#[test]
fn a_single_line_stays_one_paragraph() {
    let found = paragraphs(&markdown_of("only\n"));

    assert_eq!(found, vec!["only".to_owned()]);
}

#[test]
fn single_line_breaks_stay_and_trailing_whitespace_is_dropped() {
    let found = paragraphs(&markdown_of("a   \nb\t\n\nc\n"));

    assert_eq!(found, vec!["a\\\nb".to_owned(), "c".to_owned()]);
}

#[test]
fn docx_output_has_one_paragraph_per_group() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", "a\nb\n\nc\nd\n\ne\n");

    let docx = inspect(&convert_to(&input, OutputFormat::Docx));

    assert_eq!(docx.document.expect("document").paragraphs, 3);
}

#[test]
fn streamed_markdown_groups_paragraphs_like_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", "a\nb\n\nc\n");
    let options = options_for(OutputFormat::Markdown);
    let mut streamed = Vec::new();

    convert_to_writer(&input, &options, &mut streamed, |_| {}).unwrap();

    let streamed = String::from_utf8(streamed).unwrap();
    assert_eq!(streamed, markdown_of("a\nb\n\nc\n"));
    assert_eq!(paragraphs(&streamed).len(), 2);
}

#[test]
fn docx_output_keeps_markdown_syntax_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", "# not a heading\n* not a list\n");

    let docx = inspect(&convert_to(&input, OutputFormat::Docx));

    let document = docx.document.expect("document");
    assert_eq!(document.paragraphs, 1);
    assert!(document.text_preview.contains("# not a heading"));
}
