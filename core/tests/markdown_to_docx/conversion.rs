use super::support::*;
use crate::common::options::options_for;
use iqleb_core::rich_content::{read_docx, DocumentBlock, TextDirection};
use iqleb_core::{
    allowed_outputs, convert, default_output_format, default_output_path, inspect,
    DocumentConversionFidelity, Family, InputFormat, IqlebError, OutputFormat,
};
use std::fs;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("markdown")
        .join(name)
}

#[test]
fn markdown_matrix_and_default_name_are_narrow_and_deterministic() {
    for ext in ["md", "markdown"] {
        assert_eq!(
            InputFormat::from_extension(ext),
            Some(InputFormat::Markdown)
        );
    }
    assert_eq!(InputFormat::Markdown.family(), Family::Document);
    assert_eq!(
        allowed_outputs(InputFormat::Markdown),
        &[
            OutputFormat::Docx,
            OutputFormat::PlainText,
            OutputFormat::Html,
            OutputFormat::Epub,
            OutputFormat::Odt
        ]
    );
    assert_eq!(
        default_output_format(InputFormat::Markdown),
        OutputFormat::Docx
    );
    assert_eq!(
        default_output_path(Path::new("notes/final.report.markdown"), OutputFormat::Docx),
        PathBuf::from("notes/final.report.docx")
    );

    assert_eq!(InputFormat::Txt.family(), Family::Tabular);
    assert!(!allowed_outputs(InputFormat::Txt).contains(&OutputFormat::Docx));
    assert!(!allowed_outputs(InputFormat::Txt).contains(&OutputFormat::PlainText));
    assert_eq!(
        OutputFormat::from_extension("md"),
        Some(OutputFormat::Markdown)
    );
    assert_eq!(OutputFormat::from_extension("pdf"), Some(OutputFormat::Pdf));
    assert!(OutputFormat::from_extension("txt").is_none());
}

#[test]
fn unicode_rtl_markdown_converts_deterministically_and_reopens_through_doc3() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let source = directory.path().join("final.notes.markdown");
    fs::copy(fixture("unicode-rtl.md"), &source).expect("copy Markdown fixture");
    let source_before = fs::read(&source).expect("source bytes");
    let first = directory.path().join("first.docx");
    let second = directory.path().join("second.docx");
    let options = options_for(OutputFormat::Docx);

    let report = convert(&source, &first, &options, |_| {}).expect("Markdown conversion");
    convert(&source, &second, &options, |_| {}).expect("repeat Markdown conversion");

    assert_eq!(
        fs::read(&source).expect("source after conversion"),
        source_before
    );
    assert_eq!(
        fs::read(&first).expect("first output"),
        fs::read(&second).expect("second output"),
        "the same Markdown must produce byte-identical DOCX output"
    );
    assert_eq!(report.rows, 0, "documents do not masquerade as Arrow rows");
    assert_eq!(report.output_bytes, fs::metadata(&first).unwrap().len());
    let product = report.document.expect("structured document report");
    assert_eq!(product.pages, None);
    assert_eq!(product.fallback_pages, 0);
    assert_eq!(
        product.fidelity,
        DocumentConversionFidelity::MarkdownSemanticEditable
    );
    assert!(product.diagnostics.is_empty());

    let reopened = read_docx(&first)
        .expect("DOC-3 reopens Markdown DOCX output")
        .document;
    let blocks = &reopened.sections[0].blocks;
    assert_eq!(paragraph_text(&blocks[0]), "تقرير مرحبا");
    let DocumentBlock::Paragraph(body) = &blocks[1] else {
        panic!("expected body paragraph");
    };
    assert_eq!(body.style.direction, TextDirection::RightToLeft);
    assert!(body
        .runs
        .iter()
        .any(|run| run.text == "تأكيد مائل" && run.style.italic));
    assert!(body
        .runs
        .iter()
        .any(|run| run.text == "تأكيد عريض" && run.style.bold));
    assert!(body
        .runs
        .iter()
        .any(|run| run.text == "let قيمة = ١؛" && run.style.name.as_deref() == Some("code")));
    assert_eq!(
        body.runs
            .iter()
            .find(|run| run.text == "رابط آمن")
            .and_then(|run| run.link.as_ref())
            .map(|link| link.target.as_str()),
        Some("https://example.com/مرحبا")
    );
    assert_eq!(paragraph_text(&blocks[2]), "שלום עולם — café é 😀");
    assert!(matches!(&blocks[3], DocumentBlock::Table(table) if table.rows.len() == 2));

    let inspection = inspect(&source, None).expect("Markdown inspection");
    assert_eq!(inspection.format, InputFormat::Markdown);
    assert_eq!(inspection.family, Family::Document);
    let summary = inspection.document.expect("Markdown semantic summary");
    assert_eq!(summary.headings, 1);
    assert_eq!(summary.tables, 1);
    assert!(summary.text_preview.contains("تقرير مرحبا"));
}

#[test]
fn unsupported_markdown_is_warned_and_invalid_text_refuses_without_replacing_output() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let unsupported = directory.path().join("unsupported.md");
    let output = directory.path().join("unsupported.docx");
    fs::write(
        &unsupported,
        "> quoted\n\n- [x] task\n\n~~struck~~ and note[^1]\n\n[^1]: footnote\n",
    )
    .expect("unsupported Markdown fixture");
    let report = convert(
        &unsupported,
        &output,
        &options_for(OutputFormat::Docx),
        |_| {},
    )
    .expect("unsupported syntax is diagnosed, not hidden");
    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(diagnostics.len() >= 3);
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "block quote"));
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "task-list marker"));

    let invalid = directory.path().join("invalid.md");
    let refused_output = directory.path().join("existing.docx");
    fs::write(&invalid, [b'o', b'k', 0xff]).expect("invalid UTF-8 fixture");
    fs::write(&refused_output, b"old complete output").expect("existing output");
    let before = fs::read(&refused_output).expect("output before refusal");
    let error = convert(
        &invalid,
        &refused_output,
        &options_for(OutputFormat::Docx),
        |_| {},
    )
    .expect_err("invalid UTF-8 must refuse");
    assert!(matches!(
        error,
        IqlebError::DocumentRefused {
            code: "invalid-utf8",
            stage: "markdown-read",
            ..
        }
    ));
    assert_eq!(
        fs::read(&refused_output).expect("output after refusal"),
        before
    );
}
