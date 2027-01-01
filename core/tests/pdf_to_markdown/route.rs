use crate::pdf_to_docx_support::fixture;

use iqleb_core::rich_content::{DocumentBlock, PAGE_BREAK_MARKER};
use iqleb_core::{
    allowed_outputs, default_output_format, DocumentConversionFidelity, InputFormat, OutputFormat,
};

use super::support::{convert_to_markdown, paragraph_texts, reopened, text_page, write_pdf};

#[test]
fn pdf_offers_markdown_and_still_defaults_to_docx() {
    assert!(allowed_outputs(InputFormat::Pdf).contains(&OutputFormat::Markdown));
    assert_eq!(default_output_format(InputFormat::Pdf), OutputFormat::Docx);
}

#[test]
fn text_pages_reopen_with_a_page_break_marker_and_a_structured_report() {
    let directory = tempfile::tempdir().unwrap();
    let (report, markdown, destination) =
        convert_to_markdown(&fixture("page-tree-order.pdf"), &directory).unwrap();

    assert!(markdown.contains(PAGE_BREAK_MARKER));
    let document = report.document.expect("structured document report");
    assert_eq!(document.pages, Some(2));
    assert_eq!(document.fallback_pages, 0);
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::ReflowedEditable
    );
    assert_eq!(report.output_bytes, markdown.len() as u64);
    let reopened = reopened(&destination);
    assert_eq!(paragraph_texts(&reopened), ["First", "Second"]);
    assert!(reopened.sections[0]
        .blocks
        .iter()
        .any(|block| matches!(block, DocumentBlock::PageBreak)));
}

#[test]
fn a_rectangular_table_becomes_a_gfm_table_that_reopens() {
    let directory = tempfile::tempdir().unwrap();
    let (_, markdown, destination) =
        convert_to_markdown(&fixture("rectangular-table.pdf"), &directory).unwrap();

    assert_eq!(markdown, "| A | B |\n| --- | --- |\n| C | D |\n");
    let reopened = reopened(&destination);
    let DocumentBlock::Table(table) = &reopened.sections[0].blocks[0] else {
        panic!("expected a table");
    };
    assert_eq!(table.rows.len(), 2);
    assert!(table.rows.iter().all(|row| row.cells.len() == 2));
}

#[test]
fn list_lines_become_list_items_and_a_same_size_title_stays_a_paragraph() {
    let directory = tempfile::tempdir().unwrap();
    let page = text_page(&["Chapter One", "1. first item", "- nested item"]);
    let source = write_pdf(&directory, "outline.pdf", &[page]);
    let (_, markdown, destination) = convert_to_markdown(&source, &directory).unwrap();

    assert_eq!(markdown, "Chapter One\n\n1. first item\n\n- nested item\n");
    let reopened = reopened(&destination);
    assert!(matches!(
        &reopened.sections[0].blocks[0],
        DocumentBlock::Paragraph(paragraph) if paragraph.list.is_none() && paragraph.style.heading.is_none()
    ));
    assert_eq!(
        paragraph_texts(&reopened),
        ["Chapter One", "first item", "nested item"]
    );
}
