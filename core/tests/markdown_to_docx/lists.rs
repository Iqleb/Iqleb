use super::support::*;
use crate::common;
use crate::common::options::options_for;
use common::markdown_lists::{block_texts, LIST_ITEM_BLOCK_CASES, NESTED_LIST_CASES};
use iqleb_core::rich_content::{read_docx, Diagnostic, Document, DocumentBlock};
use iqleb_core::{convert, OutputFormat};
use std::fs;

fn assert_no_list_diagnostic(diagnostics: &[Diagnostic]) {
    assert!(diagnostics
        .iter()
        .all(|diagnostic| diagnostic.construct != "list"));
}

#[test]
fn nested_list_paragraphs_reopen_in_source_order() {
    let directory = tempfile::tempdir().expect("temporary directory");
    for (index, (name, markdown, expected)) in NESTED_LIST_CASES.iter().enumerate() {
        let source = directory.path().join(format!("nested-list-{index}.md"));
        let output = directory.path().join(format!("nested-list-{index}.docx"));
        fs::write(&source, markdown).expect("nested Markdown list");

        let report = convert(&source, &output, &options_for(OutputFormat::Docx), |_| {})
            .expect("Markdown conversion");
        assert_no_list_diagnostic(&report.document.expect("document report").diagnostics);

        let reopened = read_docx(&output).expect("reopen generated DOCX").document;
        let expected = expected
            .iter()
            .map(|text| (*text).to_owned())
            .collect::<Vec<_>>();
        assert_eq!(paragraph_texts(&reopened), expected, "{name}");
    }
}

#[test]
fn list_item_text_reopens_before_nested_blocks() {
    let directory = tempfile::tempdir().expect("temporary directory");
    for (index, (name, markdown, expected)) in LIST_ITEM_BLOCK_CASES.iter().enumerate() {
        let source = directory
            .path()
            .join(format!("list-item-blocks-{index}.md"));
        let output = directory
            .path()
            .join(format!("list-item-blocks-{index}.docx"));
        fs::write(&source, markdown).expect("Markdown list with nested blocks");

        convert(&source, &output, &options_for(OutputFormat::Docx), |_| {})
            .expect("Markdown conversion");

        let reopened = read_docx(&output).expect("reopen generated DOCX").document;
        assert_eq!(block_texts(&reopened), *expected, "{name}");
    }
}

#[test]
fn page_break_marker_in_tight_list_item_matches_loose_list() {
    let tight = markdown_to_docx_document("break_tight", "- a\n  <!-- iqleb:page-break -->\n- b\n");
    let loose =
        markdown_to_docx_document("break_loose", "- a\n\n  <!-- iqleb:page-break -->\n\n- b\n");
    let unstyled = |document: &Document| {
        document.sections[0]
            .blocks
            .iter()
            .cloned()
            .map(|block| match block {
                DocumentBlock::Paragraph(mut paragraph) => {
                    paragraph.style.name = None;
                    DocumentBlock::Paragraph(paragraph)
                }
                other => other,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(unstyled(&tight), unstyled(&loose));
    assert!(tight.sections[0]
        .blocks
        .iter()
        .any(|block| matches!(block, DocumentBlock::PageBreak)));
}

#[test]
fn page_break_marker_opening_a_list_item_leaves_no_empty_paragraph() {
    let document =
        markdown_to_docx_document("break_item_start", "- <!-- iqleb:page-break -->\n- b\n");
    let blocks = &document.sections[0].blocks;
    assert!(blocks
        .iter()
        .any(|block| matches!(block, DocumentBlock::PageBreak)));
    assert!(!blocks
        .iter()
        .any(|block| matches!(block, DocumentBlock::Paragraph(_))
            && paragraph_text(block).is_empty()));
}

#[test]
fn tight_list_item_rule_and_html_block_keep_paragraphs_separate_in_docx() {
    for (name, markdown) in [
        ("rule_glue", "- Step one\n  ***\n  Step two\n- Next\n"),
        (
            "html_glue",
            "- Step one\n  <!-- note -->\n  Step two\n- Next\n",
        ),
    ] {
        let document = markdown_to_docx_document(name, markdown);
        assert_eq!(
            block_texts(&document),
            ["Step one", "Step two", "Next"],
            "{name}"
        );
    }
}
