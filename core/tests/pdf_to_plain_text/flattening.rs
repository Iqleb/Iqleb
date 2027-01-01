use crate::common::options::options_for;
use std::fs;

use iqleb_core::rich_content::{DiagnosticAction, DiagnosticCode};
use iqleb_core::{convert, DocumentConversionFidelity, OutputFormat};

use super::support::{
    docx_paragraph_texts, fixture, lines, output, plain_text_of, to_plain_text, write_pdf,
};

#[test]
fn lines_become_blank_line_separated_paragraphs_in_reading_order() {
    let directory = tempfile::tempdir().expect("directory");
    let content = lines(&[
        (72, 720, "Quarterly report"),
        (72, 700, "Revenue grew"),
        (72, 686, "across all regions"),
    ]);
    let source = write_pdf(&directory, "lines.pdf", &[content]);

    assert_eq!(
        plain_text_of(&source, &directory),
        "Quarterly report\n\nRevenue grew\n\nacross all regions\n"
    );
}

#[test]
fn pages_continue_one_flow_without_markers() {
    let directory = tempfile::tempdir().expect("directory");
    let first = lines(&[(72, 720, "First page")]);
    let second = lines(&[(72, 720, "Second page")]);
    let source = write_pdf(&directory, "pages.pdf", &[first, second]);

    assert_eq!(
        plain_text_of(&source, &directory),
        "First page\n\nSecond page\n"
    );
}

#[test]
fn rectangular_tables_use_the_documented_cell_separator() {
    let directory = tempfile::tempdir().expect("directory");
    let text = plain_text_of(&fixture("rectangular-table.pdf"), &directory);

    assert!(text.contains(" | "), "{text:?}");
    assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
    assert!(!text.contains('\r'));
}

#[test]
fn aligned_columns_read_as_a_table() {
    let directory = tempfile::tempdir().expect("directory");
    let content = lines(&[
        (72, 720, "Left one"),
        (72, 700, "Left two"),
        (330, 720, "Right one"),
        (330, 700, "Right two"),
    ]);
    let source = write_pdf(&directory, "columns.pdf", &[content]);

    assert_eq!(
        plain_text_of(&source, &directory),
        "Left one | Right one\nLeft two | Right two\n"
    );
}

#[test]
fn unaligned_columns_refuse_as_they_do_for_docx() {
    let directory = tempfile::tempdir().expect("directory");
    let content = lines(&[
        (72, 720, "Left one"),
        (72, 700, "Left two"),
        (330, 711, "Right one"),
        (330, 691, "Right two"),
        (330, 671, "Right three"),
    ]);
    let source = write_pdf(&directory, "staggered.pdf", &[content]);
    let docx = output(&directory, "staggered.docx");
    let options = options_for(OutputFormat::Docx);

    let text_error = to_plain_text(&source, &output(&directory, "staggered.txt"))
        .expect_err("plain text refuses");
    let docx_error = convert(&source, &docx, &options, |_| {}).expect_err("DOCX refuses");

    assert_eq!(
        format!("{text_error:?}").replace(".txt", ""),
        format!("{docx_error:?}").replace(".docx", "")
    );
}

#[test]
fn arabic_and_hebrew_match_the_docx_route() {
    let directory = tempfile::tempdir().expect("directory");
    let content = lines(&[
        (
            72,
            720,
            "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}",
        ),
        (
            72,
            700,
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
        ),
        (
            72,
            680,
            "\u{661}\u{662}\u{663} Report \u{5d0}\u{5d1}\u{5d2}",
        ),
    ]);
    let source = write_pdf(&directory, "bidi.pdf", &[content]);

    let text = plain_text_of(&source, &directory);

    assert_eq!(
        text,
        docx_paragraph_texts(&source, &directory).join("\n\n") + "\n"
    );
    assert!(
        text.contains('\u{645}') && text.contains('\u{5e9}'),
        "{text:?}"
    );
}

#[test]
fn output_is_deterministic_and_reports_flattening() {
    let directory = tempfile::tempdir().expect("directory");
    let content = lines(&[(72, 720, "Stable bytes")]);
    let source = write_pdf(&directory, "stable.pdf", &[content]);
    let first = output(&directory, "first.txt");
    let second = output(&directory, "second.txt");

    let report = to_plain_text(&source, &first).expect("first conversion");
    to_plain_text(&source, &second).expect("second conversion");

    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    let document = report.document.expect("document report");
    assert_eq!(document.pages, Some(1));
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::PlainTextFlattened
    );
    assert!(document.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == DiagnosticCode::FidelityLoss
            && diagnostic.action == DiagnosticAction::Flattened
    }));
}
