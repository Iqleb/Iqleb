use super::docx_import_support::{body_document, document_parts, fixture, paragraph_texts};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::inspect;
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::Document;
use iqleb_core::rich_content::DocumentBlock;
use std::fs::{self};

const PAGE_BREAK_BODY: &str = r#"
<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr><w:r><w:t>End of chapter one.</w:t></w:r><w:r><w:br w:type="page"/></w:r><w:r><w:t>Chapter two begins.</w:t></w:r></w:p>
<w:p><w:r><w:t>Chapter two, second paragraph.</w:t></w:r></w:p>
<w:p><w:r><w:br w:type="page"/></w:r><w:r><w:t>Chapter three text.</w:t></w:r></w:p>
<w:p><w:r><w:t>Before</w:t><w:br w:type="page"/><w:t>inside one run</w:t><w:br w:type="page"/><w:t>twice</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">See </w:t></w:r><w:hyperlink w:anchor="top"><w:r><w:t>link</w:t></w:r><w:r><w:br w:type="page"/></w:r><w:r><w:t>after link</w:t></w:r></w:hyperlink></w:p>
<w:p><w:r><w:t>Ends the page.</w:t></w:r><w:r><w:br w:type="page"/></w:r></w:p>
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
<w:p><w:r><w:t>Last.</w:t></w:r></w:p>
"#;

fn block_summary(document: &Document) -> Vec<String> {
    document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(format!(
                "{}|{}",
                paragraph.style.name.as_deref().unwrap_or(""),
                paragraph
                    .runs
                    .iter()
                    .map(|run| run.text.as_str())
                    .collect::<String>()
            )),
            DocumentBlock::PageBreak => Some("BREAK".to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn page_break_inside_a_paragraph_splits_it_in_place() {
    let (temp, path) = fixture(&document_parts(&body_document(PAGE_BREAK_BODY)));
    let report = read_docx(&path).expect("page-break DOCX imports");
    assert_eq!(
        block_summary(&report.document),
        [
            "Quote|End of chapter one.",
            "BREAK",
            "Quote|Chapter two begins.",
            "|Chapter two, second paragraph.",
            "BREAK",
            "|Chapter three text.",
            "|Before",
            "BREAK",
            "|inside one run",
            "BREAK",
            "|twice",
            "|See link",
            "BREAK",
            "|after link",
            "|Ends the page.",
            "BREAK",
            "BREAK",
            "|Last.",
        ]
    );

    let markdown_path = temp.path().join("breaks.md");
    to_markdown(&path, &markdown_path).expect("Markdown conversion");
    let markdown = fs::read_to_string(markdown_path).expect("Markdown");
    assert!(
        markdown.starts_with(
            "End of chapter one.\n\n<!-- iqleb:page-break -->\n\nChapter two begins.\n\n"
        ),
        "{markdown}"
    );

    let text_path = temp.path().join("breaks.txt");
    to_plain_text(&path, &text_path).expect("plain-text conversion");
    let text = fs::read_to_string(text_path).expect("plain text");
    assert!(
        !text.contains("one.Chapter") && !text.contains("Beforeinside"),
        "{text}"
    );
}

fn body_document_without_section(body: &str) -> String {
    body_document(body).replace("<w:sectPr/>", "")
}

#[test]
fn a_body_without_section_properties_imports_as_one_default_section() {
    let document = body_document_without_section(
        "<w:p><w:r><w:t>Revenue grew by 4 percent.</w:t></w:r></w:p>",
    );
    let (temp, path) = fixture(&document_parts(&document));
    let report = read_docx(&path).expect("DOCX without sectPr imports");
    assert_eq!(
        paragraph_texts(&report.document),
        ["Revenue grew by 4 percent."]
    );

    let markdown = temp.path().join("nosectpr.md");
    to_markdown(&path, &markdown).expect("DOCX Markdown conversion");
    assert!(fs::read_to_string(&markdown)
        .expect("Markdown output")
        .contains("Revenue grew by 4 percent."));
}

#[test]
fn an_empty_body_without_section_properties_imports_as_one_default_section() {
    let (_temp, path) = fixture(&document_parts(&body_document_without_section("")));
    let report = read_docx(&path).expect("empty DOCX without sectPr imports");
    assert_eq!(paragraph_texts(&report.document), Vec::<String>::new());
}

#[test]
fn text_preview_separates_paragraphs_table_cells_headers_and_footers() {
    let body = String::from(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Quarterly Report</w:t></w:r></w:p><w:p><w:r><w:t>Revenue grew.</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Region</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Total</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>North</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>120</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/><w:p><w:r><w:t>Next steps</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rHeader"/><w:footerReference w:type="default" r:id="rFooter"/></w:sectPr></w:body></w:document>"#,
    );
    let (_temp, path) = fixture(&document_parts(&body));
    let preview = inspect(&path, None)
        .expect("DOCX inspection")
        .document
        .expect("document inspection payload")
        .text_preview;
    assert!(
        preview.starts_with(
            "Quarterly Report Revenue grew. Region Total North 120 Next steps Representative header Representative footer"
        ),
        "{preview}"
    );
    assert!(!preview.contains("  "), "{preview}");
    assert!(!preview.ends_with(' '), "{preview}");
}
