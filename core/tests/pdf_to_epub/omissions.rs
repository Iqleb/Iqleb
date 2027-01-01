use iqleb_core::rich_content::{DiagnosticAction, FidelityImpact};

use super::support::{convert_to_epub, image_page, text_page, write_pdf};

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
    let (report, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    assert!(!package.names.iter().any(|name| name.contains("images/")));
    let body = package.body_text();
    assert!(
        body.contains(">Before<") && body.contains(">After<"),
        "{body}"
    );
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
}

#[test]
fn flattened_page_geometry_is_reported_with_the_dropped_constructs() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "plain.pdf", &[text_page(&["Only"])]);
    let (report, _, _) = convert_to_epub(&source, &directory).unwrap();

    let diagnostics = report.document.unwrap().diagnostics;
    let geometry = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "PDF fixed-page geometry")
        .expect("geometry diagnostic");
    assert_eq!(geometry.action, DiagnosticAction::Flattened);
    assert!(
        geometry.message.contains("reflowed EPUB"),
        "{}",
        geometry.message
    );
    for dropped in ["columns", "page numbers", "headers", "footers"] {
        assert!(geometry.message.contains(dropped), "{}", geometry.message);
    }
}
