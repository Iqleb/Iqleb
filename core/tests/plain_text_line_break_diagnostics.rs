use super::docx_import_support::{body_document, document_parts, fixture};
use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, convert_to_writer, ConvertReport, OutputFormat};

fn convert_text(content: &str, to: OutputFormat) -> (ConvertReport, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "prose.txt", content);
    let output = dir.path().join("prose.out");
    let options = options_for(to);
    let report = convert(&input, &output, &options, |_| {}).expect("plain text converts");
    (report, std::fs::read(output).unwrap())
}

fn diagnostic_count(report: &ConvertReport) -> usize {
    report
        .document
        .as_ref()
        .map_or(0, |document| document.diagnostics.len())
}

#[test]
fn plain_text_line_breaks_to_markdown_raise_no_diagnostic() {
    for content in [
        "line one\nline two\n",
        "a\r\nb\r\n\r\nc\r\nd\r\n",
        "a\rb\rc\r",
        "one\ntwo  \nthree\n\n- x\n- y\n",
    ] {
        let (report, markdown) = convert_text(content, OutputFormat::Markdown);

        assert_eq!(diagnostic_count(&report), 0, "{content:?}");
        assert!(
            markdown.windows(2).any(|pair| pair == b"\\\n"),
            "{content:?}"
        );
    }
}

#[test]
fn plain_text_line_breaks_to_markdown_print_no_note() {
    let (report, _) = convert_text("line one\nline two\n", OutputFormat::Markdown);

    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn docx_line_breaks_to_markdown_keep_the_hard_line_break_diagnostic() {
    let body = "<w:p><w:r><w:t>one</w:t></w:r><w:r><w:br/></w:r><w:r><w:t>two</w:t></w:r></w:p>";
    let (_temp, input) = fixture(&document_parts(&body_document(body)));
    let output = input.with_extension("md");
    let options = options_for(OutputFormat::Markdown);

    let report = convert(&input, &output, &options, |_| {}).expect("DOCX converts");

    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.construct == "hard line break"),
        "{diagnostics:?}"
    );
}

fn streamed_hard_break_count(input: &std::path::Path) -> usize {
    let options = options_for(OutputFormat::Markdown);
    let mut streamed = Vec::new();
    let report = convert_to_writer(input, &options, &mut streamed, |_| {}).expect("streams");
    report
        .document
        .expect("document report")
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "hard line break")
        .count()
}

#[test]
fn streamed_plain_text_raises_no_diagnostic_and_streamed_docx_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let text = write_file(dir.path(), "prose.txt", "line one\nline two\n");
    let body = "<w:p><w:r><w:t>one</w:t></w:r><w:r><w:br/></w:r><w:r><w:t>two</w:t></w:r></w:p>";
    let (_temp, docx) = fixture(&document_parts(&body_document(body)));

    assert_eq!(streamed_hard_break_count(&text), 0);
    assert_eq!(streamed_hard_break_count(&docx), 1);
}
