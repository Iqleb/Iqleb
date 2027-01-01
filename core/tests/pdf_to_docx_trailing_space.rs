use iqleb_core::rich_content::{pdf_to_docx, read_docx, DocumentBlock};
use iqleb_core::ConversionCancellation;

use super::pdf_to_docx_support::{fixture, output, text, write_text_pdf};

fn paragraph_texts(source: &std::path::Path) -> Vec<String> {
    let directory = tempfile::tempdir().unwrap();
    let destination = output(&directory, "converted.docx");
    pdf_to_docx(source, &destination, &ConversionCancellation::new()).unwrap();
    read_docx(&destination).unwrap().document.sections[0]
        .blocks
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Paragraph(_)))
        .map(|block| text(block).to_owned())
        .collect()
}

#[test]
fn a_space_glyph_drawn_after_the_last_word_does_not_end_the_paragraph() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "trailing.pdf",
        "BT /F1 12 Tf 301.6 75.2 Td (1) Tj ET BT /F1 12 Tf 307.6 75.2 Td ( ) Tj ET",
    );
    assert_eq!(paragraph_texts(&source), ["1"]);
}

#[test]
fn spaces_between_pieces_of_a_line_are_kept() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "inner.pdf",
        "BT /F1 12 Tf 72 720 Td (one) Tj ET BT /F1 12 Tf 90 720 Td ( ) Tj ET BT /F1 12 Tf 96 720 Td (two) Tj ET",
    );
    assert_eq!(paragraph_texts(&source), ["one two"]);
}

#[test]
fn tagged_fixture_page_numbers_have_no_trailing_space() {
    for name in ["libreoffice-tagged-plain.pdf", "libreoffice-tagged.pdf"] {
        let paragraphs = paragraph_texts(&fixture(name));
        assert_eq!(paragraphs.last().map(String::as_str), Some("1"), "{name}");
    }
}
