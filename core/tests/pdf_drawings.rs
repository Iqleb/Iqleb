use std::path::Path;

use iqleb_core::rich_content::{Diagnostic, DiagnosticAction, DiagnosticCode};
use iqleb_core::{convert, IqlebError, OutputFormat};

use crate::common::options::options_for;

use super::pdf_to_docx_support::write_text_pdf;

const DRAWING: &str = "1 0 0 rg 72 72 200 100 re f 72 300 m 300 400 l S";
const TEXT: &str = "BT /F1 12 Tf 72 720 Td (Floor plan) Tj ET";

const REFLOWED: [OutputFormat; 5] = [
    OutputFormat::Docx,
    OutputFormat::Markdown,
    OutputFormat::Html,
    OutputFormat::Epub,
    OutputFormat::PlainText,
];

fn converted(source: &Path, to: OutputFormat) -> Result<Vec<Diagnostic>, IqlebError> {
    let output = source.with_extension(to.extension());
    convert(source, &output, &options_for(to), |_| {})
        .map(|report| report.document.unwrap().diagnostics)
}

fn drawing_notes(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.construct == "PDF drawings")
        .collect()
}

#[test]
fn a_pdf_with_only_drawings_has_no_text_for_markdown_html_or_epub() {
    let directory = tempfile::tempdir().unwrap();
    for content in [DRAWING, ""] {
        let source = write_text_pdf(&directory, "plan.pdf", content);
        for &to in &REFLOWED[1..4] {
            match converted(&source, to).unwrap_err() {
                IqlebError::DocumentRefused { code, message, .. } => {
                    assert_eq!(code, "unsupported-content", "{to:?}: {content}");
                    assert!(
                        message.contains("only images or drawings"),
                        "{to:?}: {message}"
                    );
                }
                other => panic!("{to:?}: expected a refusal, found {other:?}"),
            }
            assert!(!source.with_extension(to.extension()).exists(), "{to:?}");
        }
    }
}

#[test]
fn word_says_that_the_drawings_of_a_page_were_left_out() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(&directory, "plan.pdf", DRAWING);
    let notes = drawing_notes(converted(&source, OutputFormat::Docx).unwrap());
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].action, DiagnosticAction::Omitted);
    assert_eq!(notes[0].code, DiagnosticCode::UnsupportedContent);
    assert_eq!(notes[0].location.page, Some(1));
}

#[test]
fn drawings_beside_text_are_reported_and_the_text_converts() {
    let directory = tempfile::tempdir().unwrap();
    let drawn = write_text_pdf(&directory, "drawn.pdf", format!("{TEXT} {DRAWING}"));
    let plain = write_text_pdf(&directory, "plain.pdf", TEXT);
    for to in REFLOWED {
        let notes = drawing_notes(converted(&drawn, to).unwrap());
        assert_eq!(notes.len(), 1, "{to:?}");
        assert!(drawn.with_extension(to.extension()).exists(), "{to:?}");
        let notes = drawing_notes(converted(&plain, to).unwrap());
        assert!(notes.is_empty(), "{to:?}: {notes:?}");
    }
}

#[test]
fn table_lines_and_a_white_page_are_not_drawings() {
    let directory = tempfile::tempdir().unwrap();
    let lines = "72 700 m 300 700 l S 72 600 228 100 re S 72 500 200 1 re f";
    let white = "1 1 1 rg 0 0 612 792 re f 0 0 m 612 0 l 612 792 l 0 792 l h f";
    for (content, drawn) in [
        (format!("q {white} Q {lines} {TEXT}"), false),
        (format!("{TEXT} 0.9 g 72 600 228 100 re f"), true),
        (format!("{TEXT} 72 600 m 90 700 200 700 300 600 c S"), true),
        (format!("{TEXT} 72 600 m 300 700 l S"), true),
        (
            format!("{TEXT} 72 600 m 300 600 l 300 700 l 72 700 l h f"),
            true,
        ),
        (
            format!("{TEXT} 1 g 0 0 1 RG 72 600 m 90 700 200 700 300 600 c B"),
            true,
        ),
        (lines.to_owned(), true),
        (format!("{TEXT} q 72 600 100 50 re W n /Sh0 sh Q"), true),
        (format!("{TEXT} q 0 0 0 0 re W n /Sh0 sh Q"), false),
        (
            format!("{TEXT} 700 100 50 50 re f -100 -100 50 50 re f"),
            false,
        ),
        (
            format!("{TEXT} q 0 0 10 10 re W n 100 100 200 200 re f Q"),
            false,
        ),
        (
            format!("{TEXT} q 0 1 -1 0 612 0 cm 72 500 100 0.5 re f Q"),
            false,
        ),
        (
            format!("{TEXT} q 0 1 -1 0 612 0 cm 72 500 100 50 re f Q"),
            true,
        ),
        (format!("{TEXT} q 0 200 -200 0 400 100 cm 0 0 1 1 re f Q"), true),
        (format!("{TEXT} q 0 0.01 -0.01 0 612 0 cm 7200 5000 10000 50 re f Q"), false),
        (format!("{TEXT} q 0 1 -1 0 612 0 cm 2000 2000 100 50 re f Q"), false),
        (format!("{TEXT} q 0 1 -1 0 612 0 cm 0 0 10 10 re W n 100 100 200 200 re f Q"), false),
        (format!("{TEXT} 72 600 m 300 601.5 l S"), true),
        (format!("{TEXT} q 72 72 1 1 re 100 100 m 100 400 400 400 400 100 c W n 120 150 200 100 re f Q"), true),
        (format!("{TEXT} 8 8 m 8 108 l 9 107 l 9 8 l f"), false),
        (
            format!(
                "{TEXT} 72 700 m 300 700 l 300 701 l 72 701 l h 72 600 m 300 600 l 300 601 l h f"
            ),
            false,
        ),
        (format!("{TEXT} 72 600 m 72 700 l 172 600 l s"), true),
        (
            format!(
                "{} {white} {TEXT}",
                (0..70).map(|at| format!("/N{at} cs ")).collect::<String>()
            ),
            false,
        ),
        (white.to_owned(), false),
        (format!("q {white} Q 72 600 228 100 re f {TEXT}"), true),
        (
            format!("/DeviceCMYK cs 0 0 0 0 sc 72 600 228 100 re f {TEXT}"),
            false,
        ),
    ] {
        let source = write_text_pdf(&directory, "page.pdf", &content);
        let notes = drawing_notes(converted(&source, OutputFormat::Docx).unwrap());
        assert_eq!(!notes.is_empty(), drawn, "{content}");
    }
}
