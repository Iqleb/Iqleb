use crate::pdf_to_docx_support::fixture;
use std::fs;

use iqleb_core::{
    allowed_outputs, default_output_format, DocumentConversionFidelity, InputFormat, OutputFormat,
};

use super::support::{convert_to_epub, text_page, write_pdf};
use crate::pdf_to_docx_support::write_jpeg_pdf;

#[test]
fn pdf_offers_epub_and_still_defaults_to_docx() {
    assert!(allowed_outputs(InputFormat::Pdf).contains(&OutputFormat::Epub));
    assert_eq!(default_output_format(InputFormat::Pdf), OutputFormat::Docx);
}

#[test]
fn text_pages_become_one_reflowable_epub3_package() {
    let directory = tempfile::tempdir().unwrap();
    let (report, mut package, destination) =
        convert_to_epub(&fixture("page-tree-order.pdf"), &directory).unwrap();

    assert_eq!(package.names[0], "mimetype");
    assert_eq!(package.text("mimetype"), "application/epub+zip");
    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("version=\"3.0\""), "{opf}");
    assert!(!opf.contains("pre-paginated"), "{opf}");
    let body = package.body_text();
    assert!(
        body.contains(">First<") && body.contains(">Second<"),
        "{body}"
    );
    let document = report.document.expect("structured document report");
    assert_eq!(document.pages, Some(2));
    assert_eq!(document.fallback_pages, 0);
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::ReflowedEditable
    );
    assert_eq!(
        report.output_bytes,
        fs::metadata(&destination).unwrap().len()
    );
}

#[test]
fn repeated_conversions_write_identical_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "same.pdf", &[text_page(&["One", "Two"])]);
    let (_, first, _) = convert_to_epub(&source, &directory).unwrap();
    fs::remove_file(directory.path().join("converted.epub")).unwrap();
    let (_, second, _) = convert_to_epub(&source, &directory).unwrap();

    assert_eq!(first.bytes, second.bytes);
}

#[test]
fn a_rectangular_table_becomes_an_xhtml_table() {
    let directory = tempfile::tempdir().unwrap();
    let (_, mut package, _) =
        convert_to_epub(&fixture("rectangular-table.pdf"), &directory).unwrap();

    let body = package.body_text();
    assert!(body.contains("<table"), "{body}");
    assert_eq!(body.matches("<tr>").count(), 2, "{body}");
    for cell in ["A", "B", "C", "D"] {
        assert!(body.contains(&format!(">{cell}<")), "{body}");
    }
}

#[test]
fn a_jpeg_beside_text_becomes_a_packaged_image() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_jpeg_pdf(&directory, "caption.pdf", false);
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let image = package
        .names
        .iter()
        .find(|name| name.starts_with("OEBPS/images/"))
        .cloned()
        .expect("a packaged image");
    assert!(image.ends_with(".jpg"), "{image}");
    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("image/jpeg"), "{opf}");
    let body = package.body_text();
    assert!(body.contains("src=\"images/image-0001.jpg\""), "{body}");
    assert!(!body.contains("data:"), "{body}");
}

#[test]
fn markup_in_pdf_text_is_escaped_and_nothing_is_active() {
    let directory = tempfile::tempdir().unwrap();
    let page = text_page(&["<script>alert\\(1\\)</script>", "<img src=x onerror=boom>"]);
    let source = write_pdf(&directory, "hostile.pdf", &[page]);
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let body = package.body_text().to_ascii_lowercase();
    assert!(!body.contains("<script"), "{body}");
    assert!(!body.contains("<img src=x"), "{body}");
    assert!(body.contains("&lt;script&gt;"), "{body}");
}
