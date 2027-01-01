use crate::common::options::options_for;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, inspect, OutputFormat};

use crate::common::ods_book::{deflated, document};
use crate::common::xls_book::{write_xls, write_xls_book};
use crate::xlsb_short_records::{full, record, row, wide, workbook_parts, write_parts};

const LONG_TEXT: usize = 1_000_000;

fn write_ods(dir: &Path, name: &str, rows: &str) -> PathBuf {
    let table = format!(r#"<table:table table:name="Data">{rows}</table:table>"#);
    deflated(dir, name, document(&table))
}

fn text_cell(text: &str, columns: u64) -> String {
    format!(
        r#"<table:table-cell office:value-type="string" table:number-columns-repeated="{columns}"><text:p>{text}</text:p></table:table-cell>"#
    )
}

fn repeated_rows(rows: u64, cell: &str) -> String {
    format!(
        r#"<table:table-row><table:table-cell office:value-type="string"><text:p>h</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="{rows}">{cell}</table:table-row>"#
    )
}

fn assert_inspection_refused(book: &Path) {
    let err = inspect(book, None).unwrap_err();
    assert_eq!(err.kind(), "needs-memory", "{err}");
    assert!(err.to_string().contains("safety limit"), "{err}");
}

fn converted_csv(book: &Path) -> String {
    let output = book.with_extension("csv");
    convert(book, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap()
}

fn assert_refused_before_copying(book: &Path) {
    assert_inspection_refused(book);
    let output = book.with_extension("csv");
    let options = options_for(OutputFormat::Csv);
    let err = convert(book, &output, &options, |_| {}).unwrap_err();
    assert_eq!(err.kind(), "needs-memory", "{err}");
    assert!(!output.exists());
}

#[test]
fn repeated_long_text_cells_are_charged_before_they_are_copied() {
    let dir = tempfile::tempdir().unwrap();
    let text = "x".repeat(LONG_TEXT);
    for (name, rows, columns) in [("rows.ods", 1_000_000, 1), ("grid.ods", 100_000, 5)] {
        let rows = repeated_rows(rows, &text_cell(&text, columns));
        assert_refused_before_copying(&write_ods(dir.path(), name, &rows));
    }
}

#[test]
fn a_short_text_cell_repeated_many_times_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let rows = repeated_rows(100_000, &text_cell("x", 3));
    let book = write_ods(dir.path(), "short.ods", &rows);
    assert_eq!(converted_csv(&book).lines().count(), 100_001);
}

#[test]
fn legacy_cells_naming_one_long_string_are_charged_before_they_are_copied() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xls(dir.path(), "legacy.xls", &"x".repeat(30_000), 4_000, 2_000);
    assert_inspection_refused(&book);
}

#[test]
fn legacy_cells_naming_one_modest_string_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xls(dir.path(), "modest.xls", &"x".repeat(5_000), 600, 1);
    assert!(converted_csv(&book).contains("xxxxx"));
}

fn write_xlsb(dir: &Path, name: &str, items: &[&str], columns: u32, cells: u32) -> PathBuf {
    let count = (items.len() as u32).to_le_bytes();
    let mut strings = record(0x9F, &[count, count].concat());
    for text in items {
        let mut item = vec![0u8];
        item.extend(wide(text));
        strings.extend(record(0x13, &item));
    }
    let mut data = vec![row(0)];
    for column in 0..columns {
        let header = wide(&format!("h{column}"));
        data.push(record(0x06, &full(column, 0, &header)));
    }
    for cell in 0..cells {
        if cell % columns == 0 {
            data.push(row(cell / columns + 1));
        }
        data.push(record(0x07, &full(cell % columns, 0, &0u32.to_le_bytes())));
    }
    let mut parts = workbook_parts(&data);
    parts
        .iter_mut()
        .find(|(entry, _)| *entry == "xl/sharedStrings.bin")
        .unwrap()
        .1 = strings;
    write_parts(dir, name, parts)
}

#[test]
fn binary_cells_naming_one_long_string_are_charged_before_they_are_copied() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xlsb(
        dir.path(),
        "binary.xlsb",
        &["x".repeat(500_000).as_str()],
        100,
        400_000,
    );
    assert_inspection_refused(&book);
}

#[test]
fn binary_cells_naming_one_modest_string_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xlsb(dir.path(), "modest.xlsb", &[&"x".repeat(1_000)], 10, 200);
    assert_eq!(converted_csv(&book).lines().count(), 21);
}

#[test]
fn space_runs_in_repeated_text_cells_are_charged() {
    let dir = tempfile::tempdir().unwrap();
    let cell = r#"<table:table-cell office:value-type="string"><text:p><text:s text:c="1000000"/></text:p></table:table-cell>"#;
    let rows = repeated_rows(1_000_000, cell);
    assert_refused_before_copying(&write_ods(dir.path(), "spaces.ods", &rows));
}

#[test]
fn character_references_in_repeated_text_cells_are_charged() {
    let dir = tempfile::tempdir().unwrap();
    for (name, reference) in [("hex.ods", "&#x78;"), ("named.ods", "&amp;")] {
        let rows = repeated_rows(1_000_000, &text_cell(&reference.repeat(200_000), 1));
        assert_refused_before_copying(&write_ods(dir.path(), name, &rows));
    }
}

#[test]
fn the_last_of_two_legacy_string_tables_is_the_one_charged() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..2_000).map(|index| format!("s{index}")).collect();
    let hostile = "x".repeat(30_000);
    let book = write_xls_book(dir.path(), "tables.xls", &["a", &hostile], 4_000, &names);
    let err = inspect(&book, None).unwrap_err();
    assert_eq!(err.kind(), "needs-memory", "{err}");
}

#[test]
fn a_binary_string_table_item_over_the_record_cap_does_not_shift_later_items() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xlsb(
        dir.path(),
        "items.xlsb",
        &["x".repeat(600_000).as_str(), "a"],
        100,
        400_000,
    );
    let err = inspect(&book, None).unwrap_err();
    assert_eq!(err.kind(), "needs-memory", "{err}");
}

#[test]
fn an_element_that_only_resembles_an_annotation_is_charged() {
    let dir = tempfile::tempdir().unwrap();
    for (name, tag) in [("plain.ods", "annotation"), ("text.ods", "text:annotation")] {
        let cell = format!(
            r#"<table:table-cell office:value-type="string"><text:p>a</text:p><{tag}>{}</{tag}></table:table-cell>"#,
            "x".repeat(LONG_TEXT)
        );
        let rows = repeated_rows(1_000_000, &cell);
        assert_refused_before_copying(&write_ods(dir.path(), name, &rows));
    }
}

#[test]
fn a_negative_space_count_converts_as_it_always_did() {
    let dir = tempfile::tempdir().unwrap();
    let cell = r#"<table:table-cell office:value-type="string"><text:p>a<text:s text:c="-1"/>b</text:p></table:table-cell>"#;
    let book = write_ods(dir.path(), "negative.ods", &repeated_rows(3, cell));
    assert_eq!(converted_csv(&book).lines().count(), 4);
}

fn long_cell_with(attributes: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="string" {attributes}><text:p>{}</text:p></table:table-cell>"#,
        "x".repeat(LONG_TEXT)
    )
}

fn space_cell(attributes: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="string"><text:p><text:s {attributes}/></text:p></table:table-cell>"#
    )
}

fn value_cell(attributes: &str) -> String {
    format!(r#"<table:table-cell office:value-type="string" {attributes}/>"#)
}

fn row_with(attributes: &str) -> String {
    format!(
        "<table:table-row {attributes}>{}</table:table-row>",
        long_cell_with("")
    )
}

fn outcome(book: &Path) -> &'static str {
    let output = book.with_extension("csv");
    let options = options_for(OutputFormat::Csv);
    match convert(book, &output, &options, |_| {}) {
        Ok(_) => "converts",
        Err(error) => match error.kind() {
            "needs-memory" => "needs-memory",
            "read-failed" => "read-failed",
            other => panic!("{other}: {error}"),
        },
    }
}

#[test]
fn an_unprefixed_space_count_listed_first_does_not_hide_the_qualified_one() {
    let dir = tempfile::tempdir().unwrap();
    for (name, attributes) in [
        ("plain_first.ods", r#"c="1" text:c="1000000""#),
        ("qualified_first.ods", r#"text:c="1000000" c="1""#),
    ] {
        let rows = repeated_rows(1_000_000, &space_cell(attributes));
        assert_refused_before_copying(&write_ods(dir.path(), name, &rows));
    }
}

#[test]
fn an_unprefixed_string_value_listed_first_does_not_hide_the_qualified_one() {
    let dir = tempfile::tempdir().unwrap();
    let long = "x".repeat(LONG_TEXT);
    for (name, attributes) in [
        (
            "plain_first.ods",
            format!(r#"string-value="y" office:string-value="{long}""#),
        ),
        (
            "qualified_first.ods",
            format!(r#"office:string-value="{long}" string-value="y""#),
        ),
    ] {
        let rows = repeated_rows(1_000_000, &value_cell(&attributes));
        assert_refused_before_copying(&write_ods(dir.path(), name, &rows));
    }
}

#[test]
fn an_unprefixed_column_repeat_listed_first_does_not_hide_the_qualified_one() {
    let dir = tempfile::tempdir().unwrap();
    for (name, attributes) in [
        (
            "plain_first.ods",
            r#"number-columns-repeated="1" table:number-columns-repeated="16000""#,
        ),
        (
            "qualified_first.ods",
            r#"table:number-columns-repeated="16000" number-columns-repeated="1""#,
        ),
    ] {
        let rows = repeated_rows(1, &long_cell_with(attributes));
        assert_refused_before_copying(&write_ods(dir.path(), name, &rows));
    }
}

#[test]
fn an_unprefixed_row_repeat_listed_first_does_not_hide_the_qualified_one() {
    let dir = tempfile::tempdir().unwrap();
    for (name, attributes) in [
        (
            "plain_first.ods",
            r#"number-rows-repeated="1" table:number-rows-repeated="1000000""#,
        ),
        (
            "qualified_first.ods",
            r#"table:number-rows-repeated="1000000" number-rows-repeated="1""#,
        ),
    ] {
        assert_refused_before_copying(&write_ods(dir.path(), name, &row_with(attributes)));
    }
}

#[test]
fn an_unprefixed_attribute_alone_is_not_read_as_the_qualified_one() {
    let dir = tempfile::tempdir().unwrap();
    let long = "x".repeat(LONG_TEXT);
    for (name, rows) in [
        ("space.ods", repeated_rows(3, &space_cell(r#"c="1000000""#))),
        (
            "value.ods",
            repeated_rows(3, &value_cell(&format!(r#"string-value="{long}""#))),
        ),
        (
            "columns.ods",
            repeated_rows(1, &long_cell_with(r#"number-columns-repeated="16000""#)),
        ),
        ("rows.ods", row_with(r#"number-rows-repeated="1000000""#)),
    ] {
        assert_eq!(outcome(&write_ods(dir.path(), name, &rows)), "converts");
    }
}

#[test]
fn a_repeated_qualified_attribute_is_decided_by_its_first_occurrence_or_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let long = "x".repeat(LONG_TEXT);
    let small_first = [
        (
            "space_small.ods",
            repeated_rows(3, &space_cell(r#"text:c="1" text:c="1000000""#)),
            Some("converts"),
        ),
        (
            "value_small.ods",
            repeated_rows(
                3,
                &value_cell(&format!(
                    r#"office:string-value="y" office:string-value="{long}""#
                )),
            ),
            None,
        ),
        (
            "columns_small.ods",
            repeated_rows(
                1,
                &long_cell_with(
                    r#"table:number-columns-repeated="1" table:number-columns-repeated="16000""#,
                ),
            ),
            None,
        ),
        (
            "rows_small.ods",
            row_with(r#"table:number-rows-repeated="1" table:number-rows-repeated="1000000""#),
            Some("converts"),
        ),
    ];
    let big_first = [
        (
            "space_big.ods",
            repeated_rows(1_000_000, &space_cell(r#"text:c="1000000" text:c="1""#)),
            Some("needs-memory"),
        ),
        (
            "value_big.ods",
            repeated_rows(
                1_000_000,
                &value_cell(&format!(
                    r#"office:string-value="{long}" office:string-value="y""#
                )),
            ),
            None,
        ),
        (
            "columns_big.ods",
            repeated_rows(
                1,
                &long_cell_with(
                    r#"table:number-columns-repeated="16000" table:number-columns-repeated="1""#,
                ),
            ),
            None,
        ),
        (
            "rows_big.ods",
            row_with(r#"table:number-rows-repeated="1000000" table:number-rows-repeated="1""#),
            Some("needs-memory"),
        ),
    ];
    for (name, rows, expected) in small_first.into_iter().chain(big_first) {
        let found = outcome(&write_ods(dir.path(), name, &rows));
        match expected {
            Some(expected) => assert_eq!(found, expected, "{name}"),
            None => assert_ne!(found, "converts", "{name}"),
        }
    }
}
