use iqleb_core::rich_content::{DiagnosticAction, FidelityImpact};
use iqleb_core::IqlebError;

use super::support::{
    convert_to_html, image_page, paragraph_texts, reopened, text_page, write_pdf,
};
use crate::pdf_to_docx_support::write_jpeg_pdf;

#[test]
fn a_jpeg_beside_text_becomes_a_data_uri_image() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_jpeg_pdf(&directory, "caption.pdf", false);
    let (report, html, destination) = convert_to_html(&source, &directory).unwrap();

    assert!(
        html.contains("<img src=\"data:image/jpeg;base64,"),
        "{html}"
    );
    assert!(!html.contains("src=\"http"), "{html}");
    assert_eq!(
        paragraph_texts(&reopened(&destination)),
        ["Editable caption"]
    );
    assert!(!report
        .document
        .unwrap()
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "image"));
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
    let (report, html, destination) = convert_to_html(&source, &directory).unwrap();

    assert!(!html.contains("<img"), "{html}");
    let document = report.document.unwrap();
    assert_eq!(document.pages, Some(4));
    assert_eq!(document.fallback_pages, 2);
    let diagnostic = document
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "image-only PDF page")
        .expect("image-only page diagnostic");
    assert_eq!(diagnostic.action, DiagnosticAction::Omitted);
    assert_eq!(diagnostic.fidelity_impact, FidelityImpact::PartialContent);
    assert_eq!(diagnostic.location.page, Some(2));
    assert_eq!(
        diagnostic.reason.as_ref().map(|reason| reason.id.as_str()),
        Some("pdf-image-only-page-omitted")
    );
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
    let error = convert_to_html(&source, &directory).unwrap_err();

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
    assert!(!directory.path().join("converted.html").exists());
}

#[test]
fn flattened_page_geometry_is_reported_with_the_dropped_constructs() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "plain.pdf", &[text_page(&["Only"])]);
    let (report, _, _) = convert_to_html(&source, &directory).unwrap();

    let diagnostics = report.document.unwrap().diagnostics;
    let geometry = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "PDF fixed-page geometry")
        .expect("geometry diagnostic");
    assert_eq!(geometry.action, DiagnosticAction::Flattened);
    for dropped in ["columns", "page numbers", "headers", "footers"] {
        assert!(geometry.message.contains(dropped), "{}", geometry.message);
    }
    assert!(!diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "fixed pages"));
}
