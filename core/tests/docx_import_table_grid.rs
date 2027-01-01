use super::docx_import_support::{
    cell, diagnostic_constructs, document_parts, fixture, row, spanned_cell, table_cell_texts,
    table_document,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::rich_content::read_docx;
use std::fs::{self};

fn before_row(before: &str, cells: &[String]) -> String {
    format!(
        r#"<w:tr><w:trPr><w:gridBefore w:val="{before}"/></w:trPr>{}</w:tr>"#,
        cells.concat()
    )
}

fn after_row(after: usize, cells: &[String]) -> String {
    format!(
        r#"<w:tr><w:trPr><w:gridAfter w:val="{after}"/></w:trPr>{}</w:tr>"#,
        cells.concat()
    )
}

fn grid_table(rows: &[String]) -> String {
    format!(
        "<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid>{}</w:tbl><w:p/>",
        rows.concat()
    )
}

fn grid_texts(rows: &[String]) -> Vec<Vec<Vec<String>>> {
    let (_temp, path) = fixture(&document_parts(&table_document(&grid_table(rows))));
    table_cell_texts(&read_docx(&path).expect("grid table imports").document)
}

fn header_row() -> String {
    row(&[cell("H1"), cell("H2"), cell("H3")])
}

#[test]
fn grid_before_pads_the_row_on_the_left_in_markdown_and_plain_text() {
    let body = grid_table(&[
        header_row(),
        before_row("1", &[cell("B"), cell("C")]),
        row(&[cell("D"), cell("E"), cell("F")]),
        after_row(1, &[cell("G"), cell("H")]),
    ]);
    let (temp, path) = fixture(&document_parts(&table_document(&body)));
    let markdown = temp.path().join("gb.md");
    to_markdown(&path, &markdown).expect("Markdown conversion");
    assert_eq!(
        fs::read_to_string(&markdown).expect("Markdown output"),
        "| H1 | H2 | H3 |\n| --- | --- | --- |\n|  | B | C |\n| D | E | F |\n| G | H |  |\n"
    );
    let text = temp.path().join("gb.txt");
    to_plain_text(&path, &text).expect("plain-text conversion");
    let text = fs::read_to_string(&text).expect("plain-text output");
    assert!(text.contains(" | B | C\n"), "{text:?}");
}

#[test]
fn grid_before_of_two_skips_two_columns() {
    let tables = grid_texts(&[header_row(), before_row("2", &[cell("B")])]);
    assert_eq!(tables[0][1], vec!["", "", "B"]);
}

#[test]
fn grid_before_and_grid_after_pad_both_sides() {
    let both = format!(
        r#"<w:tr><w:trPr><w:gridBefore w:val="1"/><w:gridAfter w:val="1"/></w:trPr>{}</w:tr>"#,
        cell("M")
    );
    let tables = grid_texts(&[header_row(), both]);
    assert_eq!(tables[0][1], vec!["", "M", ""]);
}

#[test]
fn grid_before_counts_a_spanned_cell_in_grid_columns() {
    let tables = grid_texts(&[
        header_row(),
        before_row("1", &[spanned_cell("Wide", r#"<w:gridSpan w:val="2"/>"#)]),
    ]);
    assert_eq!(tables[0][1], vec!["", "Wide", ""]);
}

#[test]
fn grid_before_reports_the_irregular_table_note() {
    let (_temp, path) = fixture(&document_parts(&table_document(&grid_table(&[
        header_row(),
        before_row("1", &[cell("B"), cell("C")]),
    ]))));
    let report = read_docx(&path).expect("grid table imports");
    assert!(diagnostic_constructs(&report.document).contains(&"merged or irregular table"));
}

#[test]
fn grid_before_beyond_the_grid_stays_bounded() {
    let tables = grid_texts(&[
        header_row(),
        before_row("4000000000", &[cell("B")]),
        before_row("-1", &[cell("C")]),
        before_row("x", &[cell("D")]),
    ]);
    assert_eq!(tables[0][1], vec!["", "", "B"]);
    assert_eq!(tables[0][2], vec!["C", "", ""]);
    assert_eq!(tables[0][3], vec!["D", "", ""]);
}

fn row_of(cells: &str) -> String {
    format!("<w:tr>{cells}</w:tr>")
}

fn both_row(before: usize, after: usize, cells: &[String]) -> String {
    format!(
        r#"<w:tr><w:trPr><w:gridBefore w:val="{before}"/><w:gridAfter w:val="{after}"/></w:trPr>{}</w:tr>"#,
        cells.concat()
    )
}

fn one_column_texts(rows: &[String]) -> Vec<Vec<Vec<String>>> {
    let body = format!(
        "<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid>{}</w:tbl><w:p/>",
        rows.concat()
    );
    let (_temp, path) = fixture(&document_parts(&table_document(&body)));
    table_cell_texts(&read_docx(&path).expect("table imports").document)
}

#[test]
fn grid_before_on_the_widest_row_keeps_its_cells_aligned() {
    let tables = grid_texts(&[
        row(&[cell("H1"), cell("H2")]),
        before_row("1", &[cell("B"), cell("C")]),
    ]);
    assert_eq!(tables[0][0], vec!["H1", "H2", ""]);
    assert_eq!(tables[0][1], vec!["", "B", "C"]);
}

#[test]
fn grid_before_on_a_single_cell_row_widens_the_table() {
    let tables = grid_texts(&[row(&[cell("H1")]), before_row("1", &[cell("B")])]);
    assert_eq!(tables[0][0], vec!["H1", ""]);
    assert_eq!(tables[0][1], vec!["", "B"]);
}

#[test]
fn grid_before_of_two_on_the_only_wide_row_pads_the_other_rows() {
    let tables = grid_texts(&[before_row("2", &[cell("A")]), row(&[cell("B")])]);
    assert_eq!(tables[0][0], vec!["", "", "A"]);
    assert_eq!(tables[0][1], vec!["B", "", ""]);
}

#[test]
fn grid_before_on_a_middle_row_widens_the_rows_around_it() {
    let tables = grid_texts(&[
        row(&[cell("H1"), cell("H2")]),
        before_row("1", &[cell("B"), cell("C")]),
        row(&[cell("D"), cell("E")]),
    ]);
    assert_eq!(tables[0][0], vec!["H1", "H2", ""]);
    assert_eq!(tables[0][1], vec!["", "B", "C"]);
    assert_eq!(tables[0][2], vec!["D", "E", ""]);
}

#[test]
fn grid_after_on_the_widest_row_widens_the_table() {
    let tables = grid_texts(&[row(&[cell("H1")]), after_row(2, &[cell("B")])]);
    assert_eq!(tables[0][0], vec!["H1", "", ""]);
    assert_eq!(tables[0][1], vec!["B", "", ""]);
}

#[test]
fn grid_before_and_grid_after_together_set_the_width() {
    let tables = grid_texts(&[row(&[cell("H1")]), both_row(1, 1, &[cell("M")])]);
    assert_eq!(tables[0][0], vec!["H1", "", ""]);
    assert_eq!(tables[0][1], vec!["", "M", ""]);
}

#[test]
fn grid_after_on_a_full_row_without_a_declared_grid_reports_the_irregular_table_note() {
    let body = format!(
        "<w:tbl>{}</w:tbl><w:p/>",
        after_row(1, &[cell("A"), cell("B")])
    );
    let (_temp, path) = fixture(&document_parts(&table_document(&body)));
    let report = read_docx(&path).expect("table imports");
    assert_eq!(table_cell_texts(&report.document)[0][0], vec!["A", "B"]);
    assert!(diagnostic_constructs(&report.document).contains(&"merged or irregular table"));
}

#[test]
fn a_grid_change_does_not_widen_the_declared_grid() {
    let body = format!(
        "<w:tbl><w:tblGrid><w:gridCol/><w:tblGridChange><w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid></w:tblGridChange></w:tblGrid>{}</w:tbl><w:p/>",
        [row(&[cell("H")]), before_row("3", &[cell("B")])].concat()
    );
    let (_temp, path) = fixture(&document_parts(&table_document(&body)));
    let tables = table_cell_texts(&read_docx(&path).expect("table imports").document);
    assert_eq!(tables[0][0], vec!["H"]);
    assert_eq!(tables[0][1], vec!["B"]);
}

#[test]
fn grid_offsets_near_the_integer_limit_do_not_overflow() {
    let max = usize::MAX.to_string();
    let tables = grid_texts(&[
        header_row(),
        before_row(&max, &[cell("B")]),
        both_row(usize::MAX, usize::MAX, &[cell("M")]),
        after_row(usize::MAX, &[cell("A")]),
    ]);
    assert_eq!(tables[0][1], vec!["", "", "B"]);
    assert_eq!(tables[0][2], vec!["", "", "M"]);
    assert_eq!(tables[0][3], vec!["A", "", ""]);
}

#[test]
fn padding_that_crosses_the_model_budget_is_refused_before_it_is_allocated() {
    let wide = cell("").repeat(2000);
    let rows: Vec<String> = std::iter::once(row_of(&wide))
        .chain((0..2000).map(|_| row(&[cell("")])))
        .collect();
    let body = format!("<w:tbl>{}</w:tbl><w:p/>", rows.concat());
    let (_temp, path) = fixture(&document_parts(&table_document(&body)));
    let error = read_docx(&path).expect_err("the padded table exceeds the model budget");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");
    assert!(
        error.to_string().contains("DOCX model nodes is 8006001"),
        "{error}"
    );
}

#[test]
fn grid_before_on_every_row_of_a_declared_wide_grid_is_refused_before_it_is_allocated() {
    let columns = "<w:gridCol/>".repeat(2000);
    let rows: Vec<String> = (0..2000)
        .map(|_| before_row("1000000", &[cell("")]))
        .collect();
    let body = format!(
        "<w:tbl><w:tblGrid>{columns}</w:tblGrid>{}</w:tbl><w:p/>",
        rows.concat()
    );
    let (_temp, path) = fixture(&document_parts(&table_document(&body)));
    let error = read_docx(&path).expect_err("the padded table exceeds the model budget");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");
}

#[test]
fn grid_before_with_a_merged_cell_counts_the_span() {
    let tables = grid_texts(&[
        row(&[cell("H1"), cell("H2")]),
        before_row("1", &[spanned_cell("Wide", r#"<w:gridSpan w:val="2"/>"#)]),
        row(&[cell("D")]),
    ]);
    assert_eq!(tables[0][0], vec!["H1", "H2", ""]);
    assert_eq!(tables[0][1], vec!["", "Wide", ""]);
    assert_eq!(tables[0][2], vec!["D", "", ""]);
}

#[test]
fn grid_before_in_a_one_column_table_adds_a_column() {
    let tables = one_column_texts(&[row(&[cell("H")]), before_row("1", &[cell("B")])]);
    assert_eq!(tables[0][0], vec!["H", ""]);
    assert_eq!(tables[0][1], vec!["", "B"]);
}

#[test]
fn grid_before_and_after_of_a_million_stay_within_the_declared_grid() {
    let tables = grid_texts(&[
        header_row(),
        before_row("1000000", &[cell("B")]),
        after_row(1000000, &[cell("C")]),
        both_row(1000000, 1000000, &[cell("D")]),
    ]);
    assert_eq!(tables[0][1], vec!["", "", "B"]);
    assert_eq!(tables[0][2], vec!["C", "", ""]);
    assert_eq!(tables[0][3], vec!["", "", "D"]);
}

#[test]
fn grid_before_on_every_row_of_a_large_table_stays_within_the_grid() {
    let rows: Vec<String> = (0..2000)
        .map(|index| before_row("1000000", &[cell(&index.to_string())]))
        .collect();
    let tables = grid_texts(&rows);
    assert_eq!(tables[0].len(), 2000);
    assert!(tables[0].iter().all(|row| row.len() == 3));
}

#[test]
fn a_table_without_grid_before_is_unchanged() {
    let tables = grid_texts(&[header_row(), row(&[cell("A"), cell("B")])]);
    assert_eq!(tables[0][1], vec!["A", "B", ""]);
}
