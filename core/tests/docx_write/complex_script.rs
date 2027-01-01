use super::support::*;
use iqleb_core::rich_content::{read_docx, read_markdown, write_docx, DocumentBlock};

const COMPLEX_SCRIPT_MARKDOWN: &str = "**שלום עולם** plain: שלום\n\n*مرحبا بالعالم* plain\n\n***नमस्ते दुनिया*** plain\n\n**bold latin** and *italic latin*\n";

#[test]
fn bold_and_italic_runs_carry_complex_script_properties() {
    let document = read_markdown(COMPLEX_SCRIPT_MARKDOWN)
        .expect("read markdown")
        .document;
    let xml = package_part_of(&document, "complex-script.docx", "word/document.xml");
    assert_eq!(xml.matches("<w:b/>").count(), 3, "{xml}");
    assert_eq!(xml.matches("<w:b/><w:bCs/>").count(), 3, "{xml}");
    assert_eq!(xml.matches("<w:i/>").count(), 3, "{xml}");
    assert_eq!(xml.matches("<w:i/><w:iCs/>").count(), 3, "{xml}");
}

#[test]
fn heading_styles_are_bold_and_sized_for_complex_scripts() {
    let styles = package_part_of(&styled_document(), "heading-cs.docx", "word/styles.xml");
    for level in 1..=6 {
        let style = style_xml(&styles, &format!("Heading{level}"));
        assert!(style.contains("<w:b/><w:bCs/><w:sz "), "{style}");
        let sizes = attribute_values(style, "w:sz", "w:val");
        assert_eq!(sizes, attribute_values(style, "w:szCs", "w:val"), "{style}");
    }
    let code = style_xml_named(&styles, "code");
    assert!(!code.contains("bCs") && !code.contains("szCs"), "{code}");
}

#[test]
fn complex_script_emphasis_round_trips_through_the_reader() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, "complex-round-trip.docx");
    let document = read_markdown(COMPLEX_SCRIPT_MARKDOWN)
        .expect("read markdown")
        .document;
    write_docx(&document, &output).expect("write fixture");
    let reopened = read_docx(&output).expect("reopen").document;
    assert_eq!(reopened.sections[0].blocks, document.sections[0].blocks);
    let DocumentBlock::Paragraph(first) = &reopened.sections[0].blocks[0] else {
        panic!("first block is not a paragraph");
    };
    assert!(first.runs[0].style.bold);
}
