use iqleb_core::inspect;
use iqleb_core::rich_content::{
    PdfTablePreview, MAX_PREVIEW_TABLES, MAX_PREVIEW_TABLE_CELL_CHARS, MAX_PREVIEW_TABLE_COLUMNS,
    MAX_PREVIEW_TABLE_ROWS, MAX_TABLES,
};
use std::path::Path;

use super::direction::write_drawn;
use super::limits::wide_pdf;
use super::support::{grid_content, grid_of, read_sheets, to_xlsx, write_grid_pdf, write_pages};

fn tables(input: &Path) -> Vec<PdfTablePreview> {
    inspect(input, None)
        .unwrap()
        .pdf
        .expect("a PDF inspection")
        .pdf_tables
}

#[test]
fn the_tables_of_the_inspection_are_the_sheets_the_workbook_gets() {
    let directory = tempfile::tempdir().unwrap();
    let first = grid_content(&[
        &["Name", "Qty", "Price"],
        &["Bolt", "4", "1.50"],
        &["Nut", "9", "0.25"],
    ]);
    let second = grid_content(&[&["A", "B"], &["C", "D"]]);
    let input = write_pages(&directory, "two.pdf", "", &[first, second]);
    let found = tables(&input);
    let (report, output) = to_xlsx(&input);
    report.expect("converts");
    let sheets = read_sheets(&output);
    assert_eq!(found.len(), 2);
    assert_eq!(found.len(), sheets.len());
    for (table, sheet) in found.iter().zip(&sheets) {
        assert_eq!(table.name, sheet.name);
        assert_eq!(table.first_rows, grid_of(sheet, table.rows, table.columns));
    }
    assert_eq!((found[0].page, found[0].rows, found[0].columns), (1, 3, 3));
    assert_eq!((found[1].page, found[1].rows, found[1].columns), (2, 2, 2));
    assert_eq!(found[0].confidence, "high");
    assert_eq!(found[1].confidence, "low");
}

#[test]
fn a_right_to_left_table_lists_the_columns_the_sheet_gets() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_drawn(
        &directory,
        "arabic.pdf",
        &[
            ["جيم", "باء", "ألف"],
            ["ثاء", "تاء", "دال"],
            ["ذال", "راء", "زاي"],
        ],
    );
    let found = tables(&input);
    let (report, output) = to_xlsx(&input);
    report.expect("converts");
    let sheets = read_sheets(&output);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].first_rows, grid_of(&sheets[0], 3, 3));
    assert_eq!(found[0].first_rows[0], ["ألف", "باء", "جيم"]);
}

#[test]
fn a_page_without_a_table_lists_none() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_pages(
        &directory,
        "prose.pdf",
        "",
        &["BT /F1 10 Tf 1 0 0 1 72 700 Tm (Just a sentence.) Tj ET".to_string()],
    );
    assert!(tables(&input).is_empty());
}

#[test]
fn the_list_and_each_table_stop_at_their_bounds() {
    let directory = tempfile::tempdir().unwrap();
    let page = grid_content(&[&["A", "B"], &["C", "D"], &["E", "F"]]);
    let many = write_pages(
        &directory,
        "many.pdf",
        "",
        &vec![page; MAX_PREVIEW_TABLES + 3],
    );
    assert_eq!(tables(&many).len(), MAX_PREVIEW_TABLES);

    let long = "x".repeat(MAX_PREVIEW_TABLE_CELL_CHARS + 44);
    let rows: Vec<Vec<&str>> = (0..MAX_PREVIEW_TABLE_ROWS + 6)
        .map(|_| vec!["A", long.as_str()])
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    let tall = write_grid_pdf(&directory, "tall.pdf", &rows);
    let found = tables(&tall);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].rows, MAX_PREVIEW_TABLE_ROWS + 6);
    assert_eq!(found[0].first_rows.len(), MAX_PREVIEW_TABLE_ROWS);
    for row in &found[0].first_rows {
        assert!(row.len() <= MAX_PREVIEW_TABLE_COLUMNS);
        assert_eq!(row[1].chars().count(), MAX_PREVIEW_TABLE_CELL_CHARS);
    }
}

#[test]
fn a_file_with_more_tables_than_the_writer_takes_still_lists_the_first() {
    let directory = tempfile::tempdir().unwrap();
    let page = grid_content(&[&["A", "B"], &["C", "D"], &["E", "F"]]);
    let over = write_pages(&directory, "over.pdf", "", &vec![page; MAX_TABLES + 1]);
    let found = tables(&over);
    assert_eq!(found.len(), MAX_PREVIEW_TABLES);
    assert_eq!(found[0].name, "p1-t1");
    assert_eq!(found[0].first_rows[2], ["E", "F"]);
    assert_eq!(
        found[MAX_PREVIEW_TABLES - 1].page as usize,
        MAX_PREVIEW_TABLES
    );
    assert!(to_xlsx(&over).0.is_err());
}

#[test]
fn a_table_wider_than_sixty_four_columns_shows_the_first_sixty_four() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("wide.pdf");
    std::fs::write(&input, wide_pdf(70)).unwrap();
    let found = tables(&input);
    assert_eq!(found[0].columns, 70);
    assert_eq!(found[0].first_rows.len(), 3);
    for row in &found[0].first_rows {
        assert_eq!(row.len(), 64);
    }
}

#[test]
fn the_list_holds_thirty_two_tables() {
    let directory = tempfile::tempdir().unwrap();
    let page = grid_content(&[&["A", "B"], &["C", "D"], &["E", "F"]]);
    let many = write_pages(&directory, "many.pdf", "", &vec![page; 40]);
    assert_eq!(tables(&many).len(), 32);
}

#[test]
fn a_table_shows_its_first_ten_rows() {
    let directory = tempfile::tempdir().unwrap();
    let tall = write_grid_pdf(&directory, "tall.pdf", &[&["A", "B"] as &[&str]; 20]);
    assert_eq!(tables(&tall)[0].first_rows.len(), 10);
}
