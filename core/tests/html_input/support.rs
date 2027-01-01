pub use crate::common::rich::{
    blocks, diagnostic, paragraph_texts as texts, paragraphs, tables, text,
};
use iqleb_core::rich_content::{
    read_html_bytes, Document, DocumentBlock, HtmlImportReport, HtmlReadError,
};

pub fn read(html: impl AsRef<[u8]>) -> HtmlImportReport {
    read_html_bytes(html.as_ref(), &|| false).expect("HTML should read")
}

pub fn refuse(html: impl AsRef<[u8]>) -> HtmlReadError {
    read_html_bytes(html.as_ref(), &|| false).expect_err("HTML should be refused")
}

pub fn document(html: impl AsRef<[u8]>) -> Document {
    read(html).document
}

pub fn all_text(document: &Document) -> String {
    let mut lines = Vec::new();
    for block in blocks(document) {
        match block {
            DocumentBlock::Paragraph(paragraph) => lines.push(text(paragraph)),
            DocumentBlock::Table(table) => lines.extend(
                table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .flat_map(|cell| &cell.paragraphs)
                    .map(text),
            ),
            _ => {}
        }
    }
    lines.join("\n")
}

pub fn count(document: &Document, construct: &str) -> u64 {
    use iqleb_core::rich_content::ReasonParam;
    match diagnostic(document, construct)
        .and_then(|d| d.reason.as_ref())
        .and_then(|r| r.params.get("count"))
    {
        Some(ReasonParam::Number(number)) => *number,
        other => panic!("{construct}: no count: {other:?}"),
    }
}
