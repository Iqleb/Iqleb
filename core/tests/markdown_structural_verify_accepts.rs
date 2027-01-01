use crate::common::rich::{document_of as document, text_paragraph as paragraph};
use std::fs;

use iqleb_core::rich_content::{
    read_markdown, verify_markdown_structure, write_markdown, Document, DocumentBlock, InlineImage,
    ListItem, Run, SimpleTable, TableCell, TableRow,
};

const RICH: &str = "# Title\n\nalpha & <beta> with `code | pipe` and **bold** _italic_\n\n- one\n- two\n  - nested\n\n1. first\n2. second\n\n| a | b |\n|---|---|\n| 1 | 2 |\n| x \\| y | `p` |\n\n```rust\nfn main() {}\n```\n\n[link](https://example.com \"hint\") tail\n\nمرحبا بالعالم\n\n1\\. not a list\n\n\\- not a bullet\n\n<!-- iqleb:page-break -->\n\nlast paragraph\n";

fn accepted(document: &Document) {
    let written = write_markdown(document).expect("write markdown");
    let directory = tempfile::tempdir().expect("test directory");
    let path = directory.path().join("out.md");
    fs::write(&path, &written.markdown).expect("stage output");
    verify_markdown_structure(document, &path, written.markdown.len() as u64)
        .expect("a faithful output passes");
}

#[test]
fn a_rich_markdown_document_passes() {
    accepted(&read_markdown(RICH).expect("read markdown").document);
}

#[test]
fn right_to_left_and_escaped_block_prefixes_pass() {
    accepted(&document(vec![
        DocumentBlock::Paragraph(paragraph("مرحبا بالعالم")),
        DocumentBlock::Paragraph(paragraph("1. looks like a list")),
        DocumentBlock::Paragraph(paragraph("- looks like a bullet")),
        DocumentBlock::Paragraph(paragraph("# looks like a heading")),
        DocumentBlock::Paragraph(paragraph("| a | b |")),
        DocumentBlock::Paragraph(paragraph("  leading and trailing  ")),
    ]));
}

#[test]
fn an_empty_document_passes() {
    accepted(&Document::default());
}

#[test]
fn inline_images_and_in_cell_list_markers_pass() {
    let mut with_image = paragraph("before ");
    with_image.runs.push(Run {
        image: Some(InlineImage {
            alt_text: Some("pixel".to_owned()),
            description: None,
        }),
        ..Run::default()
    });
    with_image.runs.push(Run {
        text: " after".to_owned(),
        ..Run::default()
    });
    let mut item = paragraph("cell item");
    item.list = Some(ListItem {
        level: 0,
        number: Some(3),
        marker: "3.".to_owned(),
    });
    let table = SimpleTable {
        rows: vec![TableRow {
            cells: vec![
                TableCell {
                    paragraphs: vec![item, paragraph("second")],
                },
                TableCell { paragraphs: vec![] },
            ],
        }],
        ..SimpleTable::default()
    };
    accepted(&document(vec![
        DocumentBlock::Paragraph(with_image),
        DocumentBlock::Table(table),
        DocumentBlock::PageBreak,
        DocumentBlock::Paragraph(paragraph("")),
    ]));
}
