use std::path::Path;

use iqleb_core::rich_content::{read_pdf, DocumentPageContent, PageElementContent};

use super::pdf_import_support::{assert_text_positions, fixture, write_pdf};

#[test]
fn aligned_text_grid_becomes_a_simple_table_only_when_the_grid_is_rectangular() {
    let path = fixture("rectangular-table.pdf");
    let report = read_pdf(&path).expect("table PDF imports");
    let elements = match &report.document.pages[0].content {
        DocumentPageContent::Semantic(elements) => elements,
        _ => panic!("table page must be semantic"),
    };
    assert_eq!(elements.len(), 1);
    let table = match &elements[0].content {
        PageElementContent::Table(table) => table,
        other => panic!("expected simple table, found {other:?}"),
    };
    assert_eq!(table.rows.len(), 2);
    assert!(table.rows.iter().all(|row| row.cells.len() == 2));
}

#[test]
fn distant_runs_on_one_baseline_are_dropped_without_overflowing() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_pdf(
        &directory,
        "distant.pdf",
        "BT /F1 12 Tf -700000000000000 720 Td (Far left) Tj 1400000000000000 0 Td (Far right) Tj ET",
    );
    let report = read_pdf(&path).expect("runs outside the page are dropped");
    assert!(matches!(
        &report.document.pages[0].content,
        DocumentPageContent::Semantic(elements) if elements.is_empty()
    ));
}

#[test]
fn a_safety_refusal_names_its_code_once() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_pdf(
        &directory,
        "columns.pdf",
        "BT /F1 12 Tf 72 720 Td (Left) Tj 300 0 Td (Right) Tj ET",
    );
    let error = read_pdf(&path).expect_err("side-by-side text must refuse");
    let rendered = error.to_string();
    assert_eq!(
        rendered.matches("unsupported-feature").count(),
        1,
        "{rendered}"
    );
    assert_eq!(rendered.matches("pdf-parser").count(), 1, "{rendered}");
}

#[test]
fn a_table_cell_drawn_as_two_runs_stays_one_cell() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_pdf(
        &directory,
        "table.pdf",
        "BT /F1 10 Tf 1 0 0 1 72 700 Tm (A) Tj (1) Tj 1 0 0 1 172 700 Tm (B) Tj \
         1 0 0 1 72 680 Tm (C) Tj 1 0 0 1 172 680 Tm (D) Tj ET",
    );
    assert_eq!(table_cells(&path), [["A1", "B"], ["C", "D"]]);
}

#[test]
fn tj_gaps_wider_than_two_ems_separate_cells_and_columns() {
    let directory = tempfile::tempdir().unwrap();
    let table = write_pdf(
        &directory,
        "tj-table.pdf",
        "BT /F1 10 Tf 72 700 Td [(A) -10000 (B)] TJ 0 -20 Td [(C) -10000 (D)] TJ ET",
    );
    assert_eq!(table_cells(&table), [["A", "B"], ["C", "D"]]);
    let list = write_pdf(
        &directory,
        "tj-list.pdf",
        "BT /F1 12 Tf 72 720 Td [(1.) -1500 (First item)] TJ ET",
    );
    assert_text_positions(&list, &[("1. First item", 914_400, 762_000)]);
    let columns = write_pdf(
        &directory,
        "tj-columns.pdf",
        "BT /F1 12 Tf 72 720 Td [(Left one) -20000 (Right one)] TJ 0 -14 Td (Left two) Tj ET",
    );
    let error = read_pdf(&columns).expect_err("side-by-side text must refuse");
    assert_eq!(error.kind(), "unsupported-feature", "{error}");
    assert!(error.to_string().contains("side by side"), "{error}");
}

#[test]
fn pieces_positioned_separately_on_one_baseline_continue_the_line() {
    let directory = tempfile::tempdir().unwrap();
    for (content, text) in [
        (
            "BT /F1 12 Tf 72 720 Td (Hello) Tj 30 0 Td (World) Tj ET",
            "HelloWorld",
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Hello) Tj 32.4 0 TD (World) Tj ET",
            "Hello World",
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Hello) Tj 1 0 0 1 102 720 Tm (World) Tj ET",
            "HelloWorld",
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Hello) Tj ET BT 104.4 720 Td (World) Tj ET",
            "Hello World",
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Hello ) Tj ET BT 1 0 0 1 108 720 Tm (World) Tj ET",
            "Hello World",
        ),
        (
            "BT /F1 12 Tf 72 720 Td (A) Tj ET BT 78 720 Td (B) Tj ET BT 84 720 Td (C) Tj ET",
            "ABC",
        ),
    ] {
        let path = write_pdf(&directory, "pieces.pdf", content);
        assert_text_positions(&path, &[(text, 914_400, 762_000)]);
    }
}

#[test]
fn pieces_on_other_baselines_or_beyond_the_gap_or_overlapping_still_refuse() {
    let directory = tempfile::tempdir().unwrap();
    for content in [
        "BT /F1 12 Tf 72 720 Td (Hello) Tj 80 0 Td (World) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Hello) Tj 45 0 Td (World) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Hello) Tj 15 0 Td (World) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Hello) Tj 1 0 0 1 102 724 Tm (World) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Hello) Tj ET BT /F1 8 Tf 102 724 Td (2) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Left one) Tj 200 0 Td (Right one) Tj -200 -14 Td (Left two) Tj ET",
    ] {
        let path = write_pdf(&directory, "refused.pdf", content);
        let error = read_pdf(&path).expect_err("side-by-side text must refuse");
        assert_eq!(error.kind(), "unsupported-feature", "{content}: {error}");
        assert!(
            error.to_string().contains("side by side"),
            "{content}: {error}"
        );
    }
}

#[test]
fn table_cells_positioned_separately_stay_cells_when_close_together() {
    let directory = tempfile::tempdir().unwrap();
    for gap in [1.5, 3.0] {
        let second = 72.0 + 24.0 + gap * 10.0;
        let content = format!(
            "BT /F1 10 Tf 1 0 0 1 72 700 Tm (Name) Tj 1 0 0 1 {second} 700 Tm (Qty) Tj \
             1 0 0 1 72 680 Tm (Apple) Tj 1 0 0 1 {second} 680 Tm (3) Tj ET"
        );
        let path = write_pdf(&directory, "cells.pdf", &content);
        assert_eq!(
            table_cells(&path),
            [["Name", "Qty"], ["Apple", "3"]],
            "{gap}"
        );
    }
}

fn table_cells(path: &Path) -> Vec<Vec<String>> {
    let report = read_pdf(path).expect("table PDF imports");
    let DocumentPageContent::Semantic(elements) = &report.document.pages[0].content else {
        panic!("table page must be semantic");
    };
    assert_eq!(elements.len(), 1, "{elements:?}");
    let PageElementContent::Table(table) = &elements[0].content else {
        panic!("expected simple table, found {:?}", elements[0].content);
    };
    table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| cell.paragraphs[0].runs[0].text.clone())
                .collect()
        })
        .collect()
}
