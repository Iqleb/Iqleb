use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use rust_xlsxwriter::{Format, Note, Url, Workbook};
use std::path::Path;

const BUILTIN_IDS: [u8; 13] = [2, 3, 4, 9, 10, 11, 12, 13, 37, 38, 39, 40, 49];

fn layout_workbook(path: &Path) {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet().set_name("S").unwrap();
    let header = [
        "pct",
        "cur",
        "frac",
        "sci",
        "text",
        "merged",
        "hidden_col",
        "link",
        "note",
        "covered",
    ];
    for (column, name) in header.iter().enumerate() {
        sheet.write_string(0, column as u16, *name).unwrap();
    }
    let format = |code: &str| Format::new().set_num_format(code);
    sheet
        .write_number_with_format(1, 0, 0.256, &format("0.0%"))
        .unwrap();
    sheet
        .write_number_with_format(1, 1, 1234.5, &format("\"$\"#,##0.00"))
        .unwrap();
    sheet
        .write_number_with_format(1, 2, 0.75, &format("# ?/?"))
        .unwrap();
    sheet
        .write_number_with_format(1, 3, 12345678.9, &format("0.00E+00"))
        .unwrap();
    sheet
        .write_number_with_format(1, 4, 42.0, &format("@"))
        .unwrap();
    sheet
        .merge_range(1, 5, 2, 5, "top-left", &Format::new())
        .unwrap();
    sheet.write_number(1, 6, 7.0).unwrap();
    sheet
        .write_url_with_text(1, 7, Url::new("https://example.com/x"), "click me")
        .unwrap();
    sheet.write_string(1, 8, "has comment").unwrap();
    sheet.insert_note(1, 8, &Note::new("a note")).unwrap();
    sheet
        .merge_range(1, 9, 2, 9, "tl2", &Format::new())
        .unwrap();
    sheet.write_number(2, 9, 99.0).unwrap();
    for (column, value) in [0.5, 5.0, 0.5, 1.0, 5.0].iter().enumerate() {
        sheet.write_number(2, column as u16, *value).unwrap();
    }
    sheet.write_number(2, 6, 8.0).unwrap();
    for (column, value) in [0.1, 1.0, 0.1, 1.0, 1.0].iter().enumerate() {
        sheet.write_number(3, column as u16, *value).unwrap();
    }
    sheet.write_string(3, 5, "after hidden").unwrap();
    sheet.write_number(3, 6, 9.0).unwrap();
    sheet.write_string(4, 0, "filtered").unwrap();
    sheet.write_string(4, 5, "x").unwrap();
    sheet.write_number(4, 6, 1.0).unwrap();
    sheet.autofilter(0, 0, 4, 0).unwrap();
    sheet.set_row_hidden(2).unwrap();
    sheet.set_row_hidden(4).unwrap();
    sheet.set_column_hidden(6).unwrap();

    let title = workbook.add_worksheet().set_name("T").unwrap();
    title
        .merge_range(0, 0, 0, 2, "Title", &Format::new())
        .unwrap();
    for (column, name) in ["a", "b", "c"].iter().enumerate() {
        title.write_string(1, column as u16, *name).unwrap();
        title
            .write_number(2, column as u16, (column + 1) as f64)
            .unwrap();
    }

    let builtin = workbook.add_worksheet().set_name("B").unwrap();
    for (column, id) in BUILTIN_IDS.iter().enumerate() {
        builtin
            .write_string(0, column as u16, format!("id{id}"))
            .unwrap();
        builtin
            .write_number_with_format(
                1,
                column as u16,
                0.25,
                &Format::new().set_num_format_index(*id),
            )
            .unwrap();
    }
    workbook.save(path).unwrap();
}

fn csv_of(sheet: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("layout.xlsx");
    layout_workbook(&book);
    let output = dir.path().join("layout.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(SheetSelector::Name(sheet.into())),
        ..Default::default()
    };
    convert(&book, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap()
}

fn row(csv: &str, index: usize) -> Vec<&str> {
    csv.lines().nth(index).unwrap().split(',').collect()
}

#[test]
fn a_cell_converts_as_its_stored_number_when_its_format_pads_no_zeros() {
    let csv = csv_of("S");
    assert_eq!(
        row(&csv, 1)[..5],
        ["0.256", "1234.5", "0.75", "12345678.9", "42"]
    );
}

#[test]
fn hidden_rows_and_columns_are_converted_as_ordinary_data() {
    let csv = csv_of("S");
    assert_eq!(csv.lines().count(), 5);
    assert_eq!(row(&csv, 0)[6], "hidden_col");
    assert_eq!(row(&csv, 2)[6], "8");
    assert_eq!(row(&csv, 4)[..1], ["filtered"]);
}

#[test]
fn a_merged_range_keeps_its_top_left_value_and_a_covered_value_is_kept() {
    let csv = csv_of("S");
    assert_eq!(row(&csv, 1)[5], "top-left");
    assert_eq!(row(&csv, 2)[5], "");
    assert_eq!(row(&csv, 1)[9], "tl2");
    assert_eq!(row(&csv, 2)[9], "99");
}

#[test]
fn a_link_keeps_its_display_text_and_a_comment_is_not_read() {
    let csv = csv_of("S");
    assert_eq!(row(&csv, 1)[7], "click me");
    assert_eq!(row(&csv, 1)[8], "has comment");
    assert!(!csv.contains("example.com"));
    assert!(!csv.contains("a note"));
}

#[test]
fn a_title_row_above_the_table_becomes_the_header() {
    let csv = csv_of("T");
    assert_eq!(csv, "Title,column_2,column_3\na,b,c\n1,2,3\n");
}

#[test]
fn a_built_in_non_date_number_format_converts_as_its_stored_number() {
    let csv = csv_of("B");
    assert_eq!(row(&csv, 1), vec!["0.25"; BUILTIN_IDS.len()]);
}

#[test]
fn a_built_in_date_format_still_converts_as_a_date() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("date.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "when").unwrap();
    sheet
        .write_number_with_format(1, 0, 45000.0, &Format::new().set_num_format_index(14))
        .unwrap();
    workbook.save(&book).unwrap();
    let output = dir.path().join("date.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&book, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "when\n2023-03-15\n"
    );
}
