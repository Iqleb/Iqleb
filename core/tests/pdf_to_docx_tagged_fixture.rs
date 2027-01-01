use iqleb_core::rich_content::pdf_to_docx;
use iqleb_core::ConversionCancellation;

use super::pdf_to_docx_support::{document_xml_of_docx, fixture, output};

fn assert_converts_in_order(name: &str, phrases: &[&str]) {
    let directory = tempfile::tempdir().unwrap();
    let source = fixture(name);
    let destination = output(&directory, "tagged.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let xml = document_xml_of_docx(&destination);
    let mut from = 0;
    for phrase in phrases {
        let found = xml[from..]
            .find(phrase)
            .unwrap_or_else(|| panic!("{phrase} missing or out of order: {xml}"));
        from += found + phrase.len();
    }
}

#[test]
fn libreoffice_tagged_headings_and_paragraphs_convert_in_reading_order() {
    assert_converts_in_order(
        "libreoffice-tagged-plain.pdf",
        &[
            "Tagged plain",
            "Tagged Plain Report",
            "This paragraph opens the report and carries tagged text.",
            "Findings",
            "The second paragraph follows the second heading directly.",
            "A closing paragraph ends the document.",
        ],
    );
}

#[test]
fn libreoffice_tagged_list_converts_in_reading_order() {
    assert_converts_in_order(
        "libreoffice-tagged.pdf",
        &[
            "Tagged sample",
            "Tagged Sample Report",
            "This paragraph opens the report and carries literal text.",
            "Findings",
            "First finding item",
            "Second finding item",
            "Third finding item",
            "A closing paragraph ends the document.",
        ],
    );
}
