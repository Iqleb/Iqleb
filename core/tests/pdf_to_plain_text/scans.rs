use crate::common::options::options_for;
use iqleb_core::rich_content::{
    DiagnosticAction, DiagnosticCode, DiagnosticReason, FidelityImpact,
};
use iqleb_core::{convert, IqlebError, OutputFormat};

use super::support::{fixture, image_page, lines, output, plain_text_of, to_plain_text, write_pdf};

#[test]
fn image_only_pages_are_listed_and_leave_no_placeholder() {
    let directory = tempfile::tempdir().expect("directory");
    let first = lines(&[(72, 720, "Typed page")]);
    let third = lines(&[(72, 720, "Typed again")]);
    let source = write_pdf(
        &directory,
        "mixed.pdf",
        &[first, image_page(), third, image_page()],
    );
    let destination = output(&directory, "mixed.txt");

    let report = to_plain_text(&source, &destination).expect("mixed PDF converts");

    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        "Typed page\n\nTyped again\n"
    );
    let document = report.document.expect("document report");
    assert_eq!(document.fallback_pages, 2);
    let omitted: Vec<_> = document
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.code == DiagnosticCode::UnsupportedContent
                && diagnostic.action == DiagnosticAction::Omitted
        })
        .collect();
    let [scans] = omitted.as_slice() else {
        panic!("expected one report of the image-only pages, got {omitted:?}");
    };
    assert_eq!(
        scans.reason,
        Some(
            DiagnosticReason::new("pdf-image-only-page-omitted")
                .with("count", 2usize)
                .with("pages", "2, 4")
        )
    );
    assert!(plain_text_of(&source, &directory).find("[image").is_none());
}

#[test]
fn an_all_image_pdf_is_refused_naming_ocr_and_writes_nothing() {
    let directory = tempfile::tempdir().expect("directory");
    for source in [
        fixture("image-only.pdf"),
        write_pdf(&directory, "scan.pdf", &[image_page(), image_page()]),
    ] {
        let destination = output(&directory, "scan.txt");

        let error = to_plain_text(&source, &destination).expect_err("no text refuses");

        let IqlebError::DocumentRefused { message, .. } = &error else {
            panic!("expected a document refusal, got {error:?}");
        };
        assert!(message.contains("OCR"), "{message}");
        assert!(!destination.exists());
    }
}

#[test]
fn image_only_pages_past_the_diagnostic_ceiling_convert_to_docx() {
    let directory = tempfile::tempdir().expect("directory");
    let pages = vec![image_page(); 1_025];
    let source = write_pdf(&directory, "long-scan.pdf", &pages);
    let destination = output(&directory, "long-scan.docx");
    let options = options_for(OutputFormat::Docx);

    let report =
        convert(&source, &destination, &options, |_| {}).expect("1,025 image-only pages convert");

    let document = report.document.expect("document report");
    assert_eq!(document.fallback_pages, 1_025);
    let fallbacks: Vec<_> = document
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.action == DiagnosticAction::Rasterized
                && diagnostic.fidelity_impact == FidelityImpact::NonEditableFallback
        })
        .collect();
    assert_eq!(fallbacks.len(), 1);
    assert_eq!(fallbacks[0].location.page, None);
    assert!(destination.exists());
}
