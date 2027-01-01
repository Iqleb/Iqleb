use iqleb_core::rich_content::pdf_to_docx;
use iqleb_core::ConversionCancellation;

use super::pdf_to_docx_support::{
    assert_source_unchanged, document_xml_of_docx, fixture, output, source_snapshot,
};

fn converted_xml(name: &str) -> (String, Vec<String>) {
    let directory = tempfile::tempdir().unwrap();
    let destination = output(&directory, "out.docx");
    let report = pdf_to_docx(&fixture(name), &destination, &ConversionCancellation::new())
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let constructs = report
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.clone())
        .collect();
    (document_xml_of_docx(&destination), constructs)
}

fn refusal(name: &str) -> String {
    let directory = tempfile::tempdir().unwrap();
    let source = fixture(name);
    let before = source_snapshot(&source);
    let destination = output(&directory, "out.docx");
    let error = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect_err(name)
        .to_string();
    assert!(!destination.exists(), "{name} published a DOCX");
    assert_source_unchanged(&source, &before);
    error
}

fn assert_in_order(xml: &str, phrases: &[&str]) {
    let mut from = 0;
    for phrase in phrases {
        let found = xml[from..]
            .find(phrase)
            .unwrap_or_else(|| panic!("{phrase} missing or out of order: {xml}"));
        from += found + phrase.len();
    }
}

#[test]
fn libreoffice_writer_pdf_converts_text_link_and_arabic_in_order() {
    let (xml, constructs) = converted_xml("interop-libreoffice-writer.pdf");
    assert_in_order(
        &xml,
        &[
            "Quarterly Report",
            "Intro paragraph with *stars*, under_score, [brackets] and a pipe | char.",
            "Details",
            "First item",
            "Second item",
            "Step one",
            "Step two",
            "Name Value",
            "Alpha 42",
            "the documentation",
            "مرحبا بالعالم",
            "Unicode: café naïve Ελληνικά",
        ],
    );
    assert!(xml.contains("<w:hyperlink"));
    assert!(xml.contains("<w:bidi/>"));
    assert_eq!(constructs, ["PDF fixed-page geometry"]);
}

#[test]
fn libreoffice_jpeg_scan_converts_to_a_labelled_image_fallback() {
    let (xml, constructs) = converted_xml("interop-libreoffice-scanned-jpeg.pdf");
    assert!(xml.contains("<w:drawing>"));
    assert!(!xml.contains("Quarterly Report"));
    assert_eq!(constructs, ["image-only page", "PDF fixed-page geometry"]);
}

#[test]
fn libreoffice_lossless_scan_is_refused_without_ocr() {
    let error = refusal("interop-libreoffice-scanned-flate.pdf");
    assert!(
        error.contains("(unsupported-content at pdf-contents)"),
        "{error}"
    );
    assert!(error.contains("page 1 has no text"), "{error}");
}

#[test]
fn libreoffice_password_protected_pdf_is_refused() {
    let error = refusal("interop-libreoffice-encrypted.pdf");
    assert!(error.contains("(encrypted at pdf-budget)"), "{error}");
}

#[test]
fn chromium_kerned_table_header_converts_to_a_table() {
    let (xml, _) = converted_xml("interop-chromium-kerned-table.pdf");
    assert_eq!(xml.matches("<w:tbl>").count(), 1);
    assert_eq!(xml.matches("<w:tr>").count(), 4);
    assert_eq!(xml.matches("<w:tc>").count(), 8);
    assert_in_order(&xml, &["Name", "Value", "Alpha", "42", "Gamma", "19"]);
}

#[test]
fn libreoffice_three_row_table_between_paragraphs_converts_to_a_table() {
    let (xml, _) = converted_xml("interop-libreoffice-table-beside-text.pdf");
    assert_eq!(xml.matches("<w:tbl>").count(), 1);
    assert_in_order(&xml, &["Intro.", "Name", "Value", "Beta", "7", "After."]);
}
