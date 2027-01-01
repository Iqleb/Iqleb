use super::docx_import_support::{
    body_document, body_paragraphs, diagnostic_constructs, document_parts, fixture, issue_720_body,
    list_body_parts, list_outputs, list_parts, table_cell_texts, table_document, Parts, PICTURE,
};
use iqleb_core::inspect;
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::DocumentBlock;

#[test]
fn a_picture_in_a_cell_keeps_the_table_and_omits_only_the_picture() {
    let (_temp, path) = fixture(&document_parts(&table_document(&issue_720_body())));
    let report = read_docx(&path).expect("picture table imports");
    let tables = table_cell_texts(&report.document);
    assert_eq!(tables[2], vec![vec!["", "Logo"], vec!["Coffee", "4.50"]]);
    assert!(diagnostic_constructs(&report.document).contains(&"rich table-cell content"));
}

#[test]
fn an_inline_picture_keeps_the_list_marker_on_the_text_and_the_heading_whole() {
    let item = format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>{PICTURE}<w:r><w:t>Item text</w:t></w:r></w:p>"#
    );
    let heading = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r>{PICTURE}<w:r><w:t>Subtitle</w:t></w:r></w:p>"#
    );
    let (_temp, path) = fixture(&list_body_parts(&format!("{item}{heading}")));
    let report = read_docx(&path).expect("inline pictures import");
    let paragraphs: Vec<_> = body_paragraphs(&report.document).collect();
    let item = paragraphs
        .iter()
        .find(|paragraph| paragraph.runs.iter().any(|run| run.text == "Item text"))
        .expect("list item text");
    assert!(
        item.list.is_some(),
        "the text after a leading picture keeps its bullet"
    );
    let headings = paragraphs
        .iter()
        .filter(|paragraph| paragraph.style.heading.is_some())
        .count();
    assert_eq!(
        headings, 1,
        "a picture inside a heading does not add a heading"
    );
}

#[test]
fn a_leading_inline_picture_keeps_the_heading_on_the_text() {
    let heading = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>{PICTURE}<w:r><w:t>Chapter 1</w:t></w:r></w:p>"#
    );
    let (_temp, path) = fixture(&document_parts(&body_document(&heading)));
    let report = read_docx(&path).expect("leading picture imports");
    let kept = report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .any(|block| match block {
            DocumentBlock::Paragraph(paragraph) => {
                paragraph.style.heading.is_some()
                    && paragraph.runs.iter().any(|run| run.text == "Chapter 1")
            }
            _ => false,
        });
    assert!(
        kept,
        "the heading stays on the text after a leading picture"
    );
}

fn picture_namespaces_document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">
  <w:body>{body}<w:sectPr/></w:body>
</w:document>"#
    )
}

fn inline_picture(caption: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="914400"/><wp:docPr id="1" name="Picture" descr="{caption}"/><a:graphic><a:graphicData><a:blip r:embed="rImage"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}

fn sentence(properties: &str) -> String {
    format!(
        r#"<w:p><w:pPr>{properties}</w:pPr><w:r><w:t xml:space="preserve">Press </w:t></w:r>{}<w:r><w:t xml:space="preserve"> to save</w:t></w:r></w:p>"#,
        inline_picture("gear")
    )
}

fn picture_parts(body: &str) -> Parts {
    Parts {
        document: picture_namespaces_document(body),
        ..list_parts()
    }
}

#[test]
fn a_picture_inside_a_list_item_keeps_the_item_in_one_paragraph() {
    let body = sentence(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr>"#);
    let (_temp, path) = fixture(&picture_parts(&body));
    let (markdown, text) = list_outputs(&path);
    assert_eq!(markdown, "1. Press to save\n");
    assert_eq!(text, "1. Press [image: gear] to save\n");
}

#[test]
fn a_picture_inside_a_heading_keeps_the_heading_in_one_paragraph() {
    let body = sentence(r#"<w:pStyle w:val="Heading1"/>"#);
    let (_temp, path) = fixture(&picture_parts(&body));
    let (markdown, text) = list_outputs(&path);
    assert_eq!(markdown, "# Press to save\n");
    assert_eq!(text, "Press [image: gear] to save\n");
}

#[test]
fn a_picture_inside_a_table_cell_keeps_the_cell_text_in_order() {
    let body = format!(
        "<w:tbl><w:tr><w:tc>{}</w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        sentence("")
    );
    let (_temp, path) = fixture(&picture_parts(&body));
    let (markdown, text) = list_outputs(&path);
    assert!(
        markdown.contains("Press") && markdown.contains("to save"),
        "{markdown}"
    );
    assert!(text.contains("Press") && text.contains("to save"), "{text}");
}

#[test]
fn an_inline_picture_inside_a_sentence_is_still_counted_as_an_image() {
    let (_temp, path) = fixture(&picture_parts(&sentence("")));
    let counted = inspect(&path, None)
        .expect("inspection")
        .document
        .expect("document");
    assert_eq!((counted.images, counted.paragraphs), (1, 1));
}
