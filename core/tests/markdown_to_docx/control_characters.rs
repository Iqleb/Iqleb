use super::support::*;
use crate::common::options::options_for;
use iqleb_core::rich_content::{read_docx, Diagnostic, DiagnosticAction, FidelityImpact};
use iqleb_core::{convert, inspect, OutputFormat};
use std::fs;

#[test]
fn control_characters_convert_to_docx_and_inspect_reports_them_before_conversion() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let source = directory.path().join("pages.md");
    let output = directory.path().join("pages.docx");
    fs::write(
        &source,
        "Second line here\n\n\u{c}Page two\n\nbell \u{7}\n\n\u{c}",
    )
    .expect("input");

    let summary = inspect(&source, None)
        .expect("inspection")
        .document
        .expect("Markdown semantic summary");
    for construct in ["control character U+000C", "control character U+0007"] {
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.construct == construct),
            "inspect must report {construct}"
        );
    }

    let report = convert(&source, &output, &options_for(OutputFormat::Docx), |_| {})
        .expect("control characters no longer refuse");
    assert!(report
        .document
        .expect("document report")
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "control character U+000C"));
    let reopened = read_docx(&output).expect("DOCX reads back").document;
    let texts = reopened.sections[0]
        .blocks
        .iter()
        .map(paragraph_text)
        .collect::<Vec<_>>();
    assert_eq!(texts, ["Second line here", "Page two", "bell"]);
}

#[test]
fn control_character_references_convert_to_docx_and_plain_text() {
    let directory = tempfile::tempdir().expect("temporary directory");
    for (index, reference) in ["&#1;", "&#x1F;", "&#xFFFE;"].into_iter().enumerate() {
        let source = directory.path().join(format!("ref{index}.md"));
        fs::write(&source, format!("a {reference} b\n")).expect("input");
        for (to, extension) in [
            (OutputFormat::Docx, "docx"),
            (OutputFormat::PlainText, "txt"),
        ] {
            let output = directory.path().join(format!("ref{index}.{extension}"));
            let report = convert(&source, &output, &options_for(to), |_| {})
                .unwrap_or_else(|error| panic!("{reference} to {extension}: {error:?}"));
            assert!(report
                .document
                .expect("document report")
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.construct.starts_with("control character")));
            if extension == "txt" {
                assert_eq!(fs::read_to_string(&output).expect("output").trim(), "a  b");
            } else {
                let reopened = read_docx(&output).expect("DOCX reads back").document;
                assert_eq!(paragraph_texts(&reopened), ["a  b"]);
            }
        }
    }
}

fn convert_markdown_to_docx(
    directory: &tempfile::TempDir,
    markdown: &str,
) -> (Vec<Diagnostic>, Vec<String>) {
    let source = directory.path().join("cr.md");
    let output = directory.path().join("cr.docx");
    fs::write(&source, markdown).expect("input");
    let report = convert(&source, &output, &options_for(OutputFormat::Docx), |_| {})
        .expect("a carriage return no longer refuses");
    let reopened = read_docx(&output).expect("DOCX reads back").document;
    let texts = reopened.sections[0]
        .blocks
        .iter()
        .map(paragraph_text)
        .collect();
    (report.document.expect("document report").diagnostics, texts)
}

#[test]
fn a_carriage_return_character_reference_becomes_a_located_line_break() {
    for reference in ["&#13;", "&#xD;", "&#xd;", "&#13;&#10;"] {
        let directory = tempfile::tempdir().unwrap();
        let (diagnostics, texts) =
            convert_markdown_to_docx(&directory, &format!("before{reference}after\n"));
        assert_eq!(texts, ["before\nafter"], "{reference}");
        let diagnostic = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.construct == "control character U+000D")
            .unwrap_or_else(|| panic!("missing U+000D warning: {diagnostics:?}"));
        assert_eq!(diagnostic.action, DiagnosticAction::Normalized);
        assert_eq!(diagnostic.fidelity_impact, FidelityImpact::Minor);
        assert!(
            diagnostic.message.contains("1 occurrence of U+000D")
                && diagnostic.message.contains("line 1, column 7"),
            "{}",
            diagnostic.message
        );
    }
}

#[test]
fn raw_carriage_returns_in_markdown_do_not_warn() {
    let directory = tempfile::tempdir().unwrap();
    let (diagnostics, texts) =
        convert_markdown_to_docx(&directory, "first line\r\nsecond line\r\n\r\nnext\r\n");
    assert_eq!(texts, ["first line second line", "next"]);
    assert!(diagnostics
        .iter()
        .all(|diagnostic| !diagnostic.construct.contains("U+000D")));
}

#[test]
fn many_carriage_return_references_convert_with_one_counted_warning() {
    let directory = tempfile::tempdir().unwrap();
    let markdown = format!("x{}y\n", "&#13;".repeat(100_000));
    let (diagnostics, texts) = convert_markdown_to_docx(&directory, &markdown);
    assert_eq!(texts, [format!("x{}y", "\n".repeat(100_000))]);
    let warnings = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "control character U+000D")
        .collect::<Vec<_>>();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("100000 occurrences of U+000D"));
}
