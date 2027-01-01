use crate::common::ods_book::{deflated, document};
use crate::common::options::options_for;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::path::{Path, PathBuf};

fn ods_with_tables(dir: &Path, name: &str, tables: &[(&str, &str)]) -> PathBuf {
    let body: String = tables
        .iter()
        .map(|(sheet, rows)| format!(r#"<table:table table:name="{sheet}">{rows}</table:table>"#))
        .collect();
    deflated(dir, name, document(&body))
}

fn ods_text_cell(text: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="string"><text:p>{text}</text:p></table:table-cell>"#
    )
}

fn ods_row(cells: &str) -> String {
    format!("<table:table-row>{cells}</table:table-row>")
}

fn ods_empty_columns(count: u32) -> String {
    format!(r#"<table:table-cell table:number-columns-repeated="{count}"/>"#)
}

fn ods_empty_rows(count: u32) -> String {
    format!(
        r#"<table:table-row table:number-rows-repeated="{count}"><table:table-cell/></table:table-row>"#
    )
}

const ODS_NUMBER_CELL: &str = r#"<table:table-cell office:value-type="float" office:value="7"/>"#;

fn convert_ods_to_csv(ods: &Path) -> Result<PathBuf, IqlebError> {
    let output = ods.with_extension("csv");
    let options = options_for(OutputFormat::Csv);
    convert(ods, &output, &options, |_| {}).map(|_| output)
}

fn assert_refused_beyond_grid(ods: &Path, sheet: &str) {
    let error = convert_ods_to_csv(ods).expect_err("a cell outside the Excel grid must be refused");
    assert_eq!(error.kind(), "invalid-data", "{error}");
    let message = error.to_string();
    for needle in [sheet, "16,384", "1,048,576"] {
        assert!(message.contains(needle), "{message}");
    }
}

#[test]
fn ods_cell_beyond_the_last_column_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let header = ods_text_cell("a") + &ods_empty_columns(16_383) + &ods_text_cell("b");
    let rows = ods_row(&header) + &ods_row(ODS_NUMBER_CELL);
    let ods = ods_with_tables(
        dir.path(),
        "cols_over.ods",
        &[("Fine", &ods_row(&ods_text_cell("x"))), ("Wide", &rows)],
    );

    assert_refused_beyond_grid(&ods, "Wide");
    let message = convert_ods_to_csv(&ods).unwrap_err().to_string();
    assert!(!message.contains("Fine"), "{message}");
}

#[test]
fn ods_cell_beyond_the_last_row_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let rows =
        ods_row(&ods_text_cell("a")) + &ods_empty_rows(1_048_575) + &ods_row(ODS_NUMBER_CELL);
    let ods = ods_with_tables(dir.path(), "rows_over.ods", &[("Tall", &rows)]);

    assert_refused_beyond_grid(&ods, "Tall");
}

#[test]
fn ods_repeated_data_row_crossing_the_last_row_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let repeated = format!(
        r#"<table:table-row table:number-rows-repeated="1048576">{ODS_NUMBER_CELL}</table:table-row>"#
    );
    let rows = ods_row(&ods_text_cell("a")) + &repeated;
    let ods = ods_with_tables(dir.path(), "rows_repeated.ods", &[("Tall", &rows)]);

    assert_refused_beyond_grid(&ods, "Tall");
}

#[test]
fn ods_data_row_repeated_zero_times_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let zero = format!(
        r#"<table:table-row table:number-rows-repeated="0">{ODS_NUMBER_CELL}{ODS_NUMBER_CELL}</table:table-row>"#
    );
    let rows = ods_row(&(ods_text_cell("a") + &ods_text_cell("b"))) + &zero;
    let ods = ods_with_tables(dir.path(), "zero_rows.ods", &[("Zero", &rows)]);

    let error = convert_ods_to_csv(&ods).expect_err("a zero row repeat must be refused");
    assert_eq!(error.kind(), "read-failed", "{error}");
    assert!(
        error.to_string().contains("number-rows-repeated"),
        "{error}"
    );
}

#[test]
fn ods_empty_repeats_beyond_the_grid_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let wide = ods_row(&(ods_text_cell("a") + &ods_empty_columns(20_000)));
    let trailing_columns = wide + &ods_row(ODS_NUMBER_CELL);
    let trailing_rows =
        ods_row(&ods_text_cell("a")) + &ods_row(ODS_NUMBER_CELL) + &ods_empty_rows(3_000_000);
    let formatted = ods_row(
        &(ods_text_cell("a")
            + r#"<table:table-cell table:style-name="s" table:number-columns-repeated="16383"/><table:table-cell table:style-name="s"/>"#),
    );
    let formatting_only = formatted + &ods_row(ODS_NUMBER_CELL);

    for (name, rows) in [
        ("tail_columns.ods", trailing_columns),
        ("tail_rows.ods", trailing_rows),
        ("formatting_only.ods", formatting_only),
    ] {
        let ods = ods_with_tables(dir.path(), name, &[("T", &rows)]);
        let csv = convert_ods_to_csv(&ods).unwrap_or_else(|error| panic!("{name}: {error}"));
        let text = std::fs::read_to_string(csv).unwrap();
        assert_eq!(text.lines().count(), 2, "{name}");
    }
}

#[test]
fn ods_cell_in_the_last_column_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let header = ods_text_cell("a") + &ods_empty_columns(16_382) + &ods_text_cell("b");
    let rows = ods_row(&header) + &ods_row(ODS_NUMBER_CELL);
    let ods = ods_with_tables(dir.path(), "cols_ok.ods", &[("T", &rows)]);

    let csv = convert_ods_to_csv(&ods).unwrap();
    let text = std::fs::read_to_string(csv).unwrap();
    assert_eq!(text.lines().next().unwrap().split(',').count(), 16_384);
}
