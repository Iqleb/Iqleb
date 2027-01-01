use iqleb_core::rich_content::{DiagnosticAction, FidelityImpact};
use iqleb_core::IqlebError;

use super::support::{
    convert_to_markdown, image_page, paragraph_texts, reopened, text_page, write_pdf,
};
use crate::pdf_to_docx_support::write_jpeg_pdf;

#[test]
fn an_image_beside_text_is_omitted_and_counted() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_jpeg_pdf(&directory, "caption.pdf", false);
    let (report, markdown, destination) = convert_to_markdown(&source, &directory).unwrap();

    assert!(!markdown.contains("!["));
    assert_eq!(
        paragraph_texts(&reopened(&destination)),
        ["Editable caption"]
    );
    let diagnostic = report
        .document
        .unwrap()
        .diagnostics
        .into_iter()
        .find(|diagnostic| diagnostic.construct == "image block")
        .expect("image block diagnostic");
    assert_eq!(diagnostic.action, DiagnosticAction::Omitted);
    assert_eq!(diagnostic.fidelity_impact, FidelityImpact::PartialContent);
    assert!(diagnostic.message.starts_with("1 PDF image was omitted"));
}

#[test]
fn image_only_pages_are_listed_and_the_rest_converts() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(
        &directory,
        "scan-between.pdf",
        &[
            text_page(&["Before"]),
            image_page(),
            text_page(&["After"]),
            image_page(),
        ],
    );
    let (report, _, destination) = convert_to_markdown(&source, &directory).unwrap();

    let document = report.document.unwrap();
    assert_eq!(document.pages, Some(4));
    assert_eq!(document.fallback_pages, 2);
    let diagnostic = document
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "image-only PDF page")
        .expect("image-only page diagnostic");
    assert_eq!(diagnostic.location.page, Some(2));
    assert!(
        diagnostic
            .message
            .starts_with("2 image-only PDF pages (page 2, 4)"),
        "{}",
        diagnostic.message
    );
    assert!(!document
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.message.contains("non-editable image fallback")));
    assert_eq!(
        paragraph_texts(&reopened(&destination)),
        ["Before", "After"]
    );
}

#[test]
fn an_all_image_pdf_is_refused_without_ocr_and_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "scan.pdf", &[image_page(), image_page()]);
    let error = convert_to_markdown(&source, &directory).unwrap_err();

    match error {
        IqlebError::DocumentRefused {
            code,
            stage,
            message,
            ..
        } => {
            assert_eq!(code, "unsupported-content");
            assert_eq!(stage, "reflow");
            assert!(message.contains("OCR"), "{message}");
        }
        other => panic!("expected a document refusal, found {other:?}"),
    }
    assert!(!directory.path().join("converted.md").exists());
}

#[test]
fn flattened_page_geometry_is_always_reported() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "plain.pdf", &[text_page(&["Only"])]);
    let (report, _, _) = convert_to_markdown(&source, &directory).unwrap();

    assert!(report
        .document
        .unwrap()
        .diagnostics
        .iter()
        .any(|diagnostic| {
            diagnostic.construct == "PDF fixed-page geometry"
                && diagnostic.action == DiagnosticAction::Flattened
        }));
}

#[test]
fn a_page_that_holds_only_a_drawing_leaves_the_other_pages_converted() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(
        &directory,
        "plan-between.pdf",
        &[
            text_page(&["Before"]),
            "72 72 200 100 re f".into(),
            text_page(&["After"]),
        ],
    );
    let (report, _, destination) = convert_to_markdown(&source, &directory).unwrap();

    assert_eq!(
        paragraph_texts(&reopened(&destination)),
        ["Before", "After"]
    );
    let diagnostics = report.document.unwrap().diagnostics;
    let note = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "PDF drawings")
        .expect("drawing diagnostic");
    assert_eq!(note.location.page, Some(2));
}
