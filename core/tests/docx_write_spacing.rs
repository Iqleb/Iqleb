use crate::common::packages::zip_part as part_of;
use crate::common::rich::docx_part_of_markdown;

use iqleb_core::rich_content::{pdf_to_docx, read_docx, read_markdown, write_docx};
use iqleb_core::ConversionCancellation;

use super::pdf_to_docx_support::write_text_pdf;

const MARKDOWN: &str = "# Title\n\nFirst paragraph.\n\nSecond paragraph.\n\nThird paragraph.\n\n- one\n- two\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```\ncode\n```\n";

fn styles_xml() -> String {
    docx_part_of_markdown(MARKDOWN, "word/styles.xml")
}

fn pdf_package(part: &str) -> String {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("pdf.docx");
    let source = write_text_pdf(
        &directory,
        "lines.pdf",
        "BT /F1 12 Tf 72 700 Td (First line) Tj 0 -14 Td (Second line) Tj ET",
    );
    pdf_to_docx(&source, &output, &ConversionCancellation::new()).expect("convert fixture");
    part_of(&output, part)
}

fn style_xml<'a>(styles: &'a str, id: &str) -> &'a str {
    let start = styles
        .find(&format!("w:styleId=\"{id}\""))
        .unwrap_or_else(|| panic!("style {id} is defined"));
    let end = styles[start..].find("</w:style>").expect("style end") + start;
    &styles[start..end]
}

#[test]
fn body_paragraphs_default_to_space_after() {
    let styles = styles_xml();
    let defaults = "<w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:after=\"160\"/></w:pPr></w:pPrDefault></w:docDefaults>";
    let defaults_at = styles.find(defaults).expect("document defaults");
    assert!(defaults_at < styles.find("<w:style ").expect("first style"));
}

#[test]
fn normal_does_not_override_the_default_spacing() {
    let styles = styles_xml();
    assert!(!style_xml(&styles, "Normal").contains("<w:spacing"));
}

#[test]
fn table_cells_stay_tight() {
    let styles = styles_xml();
    let style = style_xml(&styles, "TableGrid");
    assert!(
        style.contains(
            "<w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:tblPr>"
        ),
        "{style}"
    );
}

#[test]
fn headings_keep_their_own_spacing() {
    let styles = styles_xml();
    for level in 1..=6 {
        let style = style_xml(&styles, &format!("Heading{level}"));
        assert!(
            style.contains("<w:spacing w:before=\"240\" w:after=\"120\"/>"),
            "{style}"
        );
    }
}

#[test]
fn spacing_does_not_change_what_the_reader_returns() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("round-trip.docx");
    let document = read_markdown(MARKDOWN).expect("read markdown").document;
    write_docx(&document, &output).expect("write fixture");
    let reopened = read_docx(&output).expect("reopen").document;
    assert_eq!(reopened.sections[0].blocks, document.sections[0].blocks);
}

#[test]
fn pdf_text_lines_use_the_tight_style() {
    let styles = pdf_package("word/styles.xml");
    let tight = style_xml(&styles, "IqlebParagraphStyle1");
    assert!(tight.contains("<w:name w:val=\"Iqleb tight\"/>"), "{tight}");
    assert!(
        tight.contains("<w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"0\"/></w:pPr>"),
        "{tight}"
    );
    let body = pdf_package("word/document.xml");
    assert!(body.contains("<w:pStyle w:val=\"IqlebParagraphStyle1\"/>"));
}

#[test]
fn markdown_paragraphs_do_not_use_the_tight_style() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("markdown.docx");
    let document = read_markdown("First paragraph.\n\nSecond paragraph.\n")
        .expect("read markdown")
        .document;
    write_docx(&document, &output).expect("write fixture");
    assert!(
        !part_of(&output, "word/document.xml").contains("<w:pStyle w:val=\"IqlebParagraphStyle")
    );
    assert!(!part_of(&output, "word/styles.xml").contains("Iqleb tight"));
}
