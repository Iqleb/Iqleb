use iqleb_core::rich_content::{read_pdf, DocumentPageContent, PageElementContent};

use super::support::{grid_content, grid_of, read_sheets, to_xlsx, write_grid_pdf, write_pages};

fn extracted_cells(path: &std::path::Path) -> Vec<Vec<String>> {
    let report = read_pdf(path).expect("PDF imports");
    let DocumentPageContent::Semantic(elements) = &report.document.pages[0].content else {
        panic!("semantic page");
    };
    let PageElementContent::Table(table) = &elements[0].content else {
        panic!("table");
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

#[test]
fn a_detected_table_is_one_sheet_named_by_page_and_order() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(
        &directory,
        "statement.pdf",
        &[
            &["Item", "2024", "2023"],
            &["Revenue", "1,204.50", "1.100,00"],
            &["Costs", "(80)", "007"],
        ],
    );
    let (report, output) = to_xlsx(&input);
    let report = report.expect("table PDF converts");
    let sheets = read_sheets(&output);
    assert_eq!(sheets.len(), 1);
    assert_eq!(sheets[0].name, "p1-t1");
    assert_eq!(report.rows, 3);
    assert!(report.document.is_none());
}

#[test]
fn cells_are_the_extracted_text_with_no_typing_cleanup_or_header_row() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(
        &directory,
        "text-first.pdf",
        &[
            &["007", "1e3", "=1+1"],
            &["<b>&", "2024-01-31", "0.10"],
            &["TRUE", "-0", "1/2"],
        ],
    );
    let expected = extracted_cells(&input);
    let (report, output) = to_xlsx(&input);
    report.expect("converts");
    let sheets = read_sheets(&output);
    assert_eq!(grid_of(&sheets[0], 3, 3), expected);
    assert_eq!(expected[0], ["007", "1e3", "=1+1"]);
}

#[test]
fn every_table_page_becomes_its_own_sheet_in_page_order() {
    let directory = tempfile::tempdir().unwrap();
    let first = grid_content(&[&["A", "B"], &["C", "D"], &["E", "F"]]);
    let second = grid_content(&[&["G", "H", "I"], &["J", "K", "L"], &["M", "N", "O"]]);
    let input = write_pages(&directory, "two.pdf", "", &[first, second]);
    let (report, output) = to_xlsx(&input);
    let report = report.expect("converts");
    let sheets = read_sheets(&output);
    assert_eq!(
        sheets
            .iter()
            .map(|sheet| sheet.name.as_str())
            .collect::<Vec<_>>(),
        ["p1-t1", "p2-t1"]
    );
    assert_eq!(grid_of(&sheets[0], 3, 2)[2], ["E", "F"]);
    assert_eq!(grid_of(&sheets[1], 3, 3)[2], ["M", "N", "O"]);
    assert_eq!(report.rows, 6);
}

#[test]
fn a_table_that_continues_on_the_next_page_stays_two_sheets() {
    let directory = tempfile::tempdir().unwrap();
    let rows: [&[&str]; 3] = [&["1", "a"], &["2", "b"], &["3", "c"]];
    let page = grid_content(&rows);
    let input = write_pages(&directory, "continued.pdf", "", &[page.clone(), page]);
    let (report, output) = to_xlsx(&input);
    report.expect("converts");
    assert_eq!(read_sheets(&output).len(), 2);
}

#[test]
fn the_summary_note_lists_each_table_with_its_shape() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(
        &directory,
        "note.pdf",
        &[&["A", "B"], &["C", "D"], &["E", "F"]],
    );
    let (report, _) = to_xlsx(&input);
    let report = report.expect("converts");
    let note = &report.notes[0];
    assert!(
        note.contains("p1-t1 (3 rows, 2 columns, left to right, high confidence)"),
        "{note}"
    );
    assert_eq!(report.note_details[0].columns, ["p1-t1"]);
}
