use super::docx_import_support::{
    cell, diagnostic_constructs, document_parts, fixture, issue_720_body, row, spanned_cell,
    table_cell_texts, table_document, Parts,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::write_docx as write_canonical_docx;
use iqleb_core::rich_content::DiagnosticAction;
use iqleb_core::rich_content::DiagnosticCode;
use iqleb_core::rich_content::DocumentBlock;
use std::fs::{self};

#[test]
fn empty_table_structures_are_omitted_or_normalized_before_roundtrip() {
    let parts = Parts {
        document: r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>Before</w:t></w:r></w:p>
    <w:tbl><w:tblPr/></w:tbl>
    <w:tbl><w:tr></w:tr></w:tbl>
    <w:tbl><w:tr><w:tc><w:tcPr/></w:tc></w:tr></w:tbl>
    <w:p><w:r><w:t>After</w:t></w:r></w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#
            .into(),
        ..Parts::default()
    };
    let (temp, path) = fixture(&parts);

    let report = read_docx(&path).expect("DOCX with empty table structures imports");
    let tables = report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Table(table) => Some(table),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(tables.len(), 1, "empty tables and rows must be omitted");
    assert_eq!(tables[0].rows.len(), 1);
    assert_eq!(tables[0].rows[0].cells.len(), 1);
    assert_eq!(
        tables[0].rows[0].cells[0].paragraphs.len(),
        1,
        "an empty cell must receive a default paragraph"
    );
    assert!(report.document.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == DiagnosticCode::UnsupportedContent
            && diagnostic.construct == "empty table"
            && diagnostic.action == DiagnosticAction::Omitted
    }));
    assert!(report.document.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == DiagnosticCode::UnsupportedContent
            && diagnostic.construct == "empty table cell"
            && diagnostic.action == DiagnosticAction::Normalized
    }));
    report
        .document
        .validate()
        .expect("normalized document remains canonical");

    let output = temp.path().join("roundtrip.docx");
    write_canonical_docx(&report.document, &output).expect("normalized document roundtrips");
    let roundtrip = read_docx(&output).expect("roundtrip DOCX reopens");
    assert_eq!(
        roundtrip
            .document
            .sections
            .iter()
            .flat_map(|section| &section.blocks)
            .filter(|block| matches!(block, DocumentBlock::Table(_)))
            .count(),
        1
    );
}

#[test]
fn a_merged_header_cell_pads_the_grid_and_keeps_every_text() {
    let (_temp, path) = fixture(&document_parts(&table_document(&issue_720_body())));
    let report = read_docx(&path).expect("merged table imports");
    let tables = table_cell_texts(&report.document);
    assert_eq!(
        tables[0],
        vec![vec!["Quarterly results", "", ""], vec!["Q1", "Q2", "Q3"]]
    );
    let flattened: Vec<_> = report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "merged or irregular table")
        .collect();
    assert_eq!(flattened.len(), 1);
    assert_eq!(flattened[0].action, DiagnosticAction::Flattened);
}

#[test]
fn a_grid_span_of_one_is_not_a_merge() {
    let (_temp, path) = fixture(&document_parts(&table_document(&issue_720_body())));
    let report = read_docx(&path).expect("no-op span imports");
    let tables = table_cell_texts(&report.document);
    assert_eq!(tables[1], vec![vec!["Item", "Price"], vec!["Tea", "3.00"]]);
    let no_op = table_document(&format!(
        "<w:tbl>{}</w:tbl>",
        row(&[spanned_cell("Only", r#"<w:gridSpan w:val="1"/>"#)])
    ));
    let (_temp, path) = fixture(&document_parts(&no_op));
    let report = read_docx(&path).expect("single cell imports");
    assert!(diagnostic_constructs(&report.document).is_empty());
}

#[test]
fn vertical_merges_and_nested_tables_keep_the_outer_text() {
    let vertical = format!(
        "<w:tbl>{}{}</w:tbl>",
        row(&[
            spanned_cell("Top", r#"<w:vMerge w:val="restart"/>"#),
            cell("B1")
        ]),
        row(&[
            "<w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>".to_owned(),
            cell("B2")
        ]),
    );
    let nested = format!(
        "<w:tbl>{}</w:tbl>",
        row(&[format!(
            "<w:tc><w:p><w:r><w:t>Outer</w:t></w:r></w:p><w:tbl>{}</w:tbl><w:p/></w:tc>",
            row(&[cell("Inner")])
        )])
    );
    let (_temp, path) = fixture(&document_parts(&table_document(&format!(
        "{vertical}<w:p/>{nested}"
    ))));
    let report = read_docx(&path).expect("vertical merge and nested table import");
    let tables = table_cell_texts(&report.document);
    assert_eq!(tables[0], vec![vec!["Top", "B1"], vec!["", "B2"]]);
    assert_eq!(tables[1], vec![vec!["Outer"]]);
    assert!(diagnostic_constructs(&report.document).contains(&"nested table"));
}

#[test]
fn markdown_and_plain_text_keep_the_text_of_merged_picture_and_multi_paragraph_cells() {
    let (_temp, path) = fixture(&document_parts(&table_document(&issue_720_body())));
    let output_dir = tempfile::tempdir().expect("output dir");
    let markdown_path = output_dir.path().join("cells.md");
    to_markdown(&path, &markdown_path).expect("markdown conversion");
    let markdown = fs::read_to_string(&markdown_path).expect("read markdown");
    assert!(
        markdown.contains("| Quarterly results |  |  |\n| --- | --- | --- |\n| Q1 | Q2 | Q3 |"),
        "{markdown}"
    );
    assert!(markdown.contains("| Item | Price |\n| --- | --- |\n| Tea | 3.00 |"));
    assert!(markdown.contains("|  | Logo |\n| --- | --- |\n| Coffee | 4.50 |"));
    assert!(markdown.contains("| Alice | 1 Main St Springfield |"));

    let text_path = output_dir.path().join("cells.txt");
    to_plain_text(&path, &text_path).expect("plain-text conversion");
    let text = fs::read_to_string(&text_path).expect("read plain text");
    for expected in [
        "Quarterly results |  | \nQ1 | Q2 | Q3",
        "Item | Price\nTea | 3.00",
        " | Logo\nCoffee | 4.50",
        "Alice | 1 Main St / Springfield",
    ] {
        assert!(text.contains(expected), "{expected:?} in {text:?}");
    }
}
