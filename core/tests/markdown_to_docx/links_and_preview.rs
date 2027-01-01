use crate::common::options::options_for;
use iqleb_core::rich_content::{read_docx, DocumentBlock};
use iqleb_core::{convert, inspect, OutputFormat};
use std::fs;

#[test]
fn a_link_with_an_at_sign_in_its_query_converts_to_a_hyperlink() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = directory.path().join("link.md");
    let output = directory.path().join("link.docx");
    fs::write(&input, "A [link](https://example.com?c=a@b.org) here.\n").expect("input");
    convert(&input, &output, &options_for(OutputFormat::Docx), |_| {})
        .expect("a link the reader keeps must be writable");
    let document = read_docx(&output).expect("docx reads back").document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("expected a paragraph");
    };
    assert!(paragraph.runs.iter().any(|run| run
        .link
        .as_ref()
        .is_some_and(|link| link.target == "https://example.com?c=a@b.org")));
}

#[test]
fn a_same_document_link_converts_to_a_bookmark_hyperlink_without_a_warning() {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = directory.path().join("readme.md");
    let output = directory.path().join("readme.docx");
    fs::write(
        &input,
        "See [the install section](#install).\n\n## Install\n",
    )
    .expect("input");
    let report =
        convert(&input, &output, &options_for(OutputFormat::Docx), |_| {}).expect("conversion");
    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(
        diagnostics
            .iter()
            .all(|d| d.construct != "unsafe hyperlink target"),
        "{diagnostics:?}"
    );
    let document = read_docx(&output).expect("docx reads back").document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("expected a paragraph");
    };
    assert!(paragraph.runs.iter().any(|run| run
        .link
        .as_ref()
        .is_some_and(|link| link.target == "#install")));
}

#[test]
fn text_preview_separates_headings_paragraphs_and_table_cells() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let source = directory.path().join("report.md");
    fs::write(
        &source,
        "# Quarterly Report\n\nRevenue grew.\n\n| Region | Total |\n|---|---|\n| North | 120 |\n\nNext steps\n",
    )
    .expect("write Markdown");
    let summary = inspect(&source, None)
        .expect("Markdown inspection")
        .document
        .expect("Markdown semantic summary");
    assert_eq!(
        summary.text_preview,
        "Quarterly Report Revenue grew. Region Total North 120 Next steps"
    );
}
