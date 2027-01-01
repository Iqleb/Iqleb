use super::super::excel_support::{hand_built_sheet, write_workbook_with_extras};
use super::support::*;
use crate::common;
use common::convert_to;
use iqleb_core::{inspect, OutputFormat};
use std::path::{Path, PathBuf};

const STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cellXfs count="3"><xf numFmtId="0"/><xf numFmtId="21"/><xf numFmtId="22"/></cellXfs>
</styleSheet>"#;
const TIME_STYLE: u32 = 1;
const DATE_TIME_STYLE: u32 = 2;

fn column(dir: &Path, style: u32, serials: &[&str]) -> PathBuf {
    styled_column(dir, "times", STYLES, style, serials, false)
}

fn assert_column(style: u32, serials: &[&str], ui_type: &str, expected: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let book = column(dir.path(), style, serials);
    assert_eq!(
        inspect(&book, None).unwrap().columns[0].ui_type.to_string(),
        ui_type,
        "{serials:?}"
    );
    assert_eq!(
        csv_of(&book),
        format!("d\n{}\n", expected.join("\n")),
        "{serials:?}"
    );
}

#[test]
fn a_time_only_cell_reaches_csv_as_a_time_without_a_date() {
    assert_column(
        TIME_STYLE,
        &["0.3541666666666667", "0.9375"],
        "string",
        &["08:30:00", "22:30:00"],
    );
}

#[test]
fn fractional_seconds_are_kept_and_the_last_instant_rounds_to_midnight() {
    assert_column(
        TIME_STYLE,
        &["0.35416956018518520", "0.5000014288888889"],
        "string",
        &["08:30:00.250", "12:00:00.123456"],
    );
    assert_column(
        TIME_STYLE,
        &["0.5", "0.9999999999999999"],
        "string",
        &["12:00:00", "00:00:00"],
    );
}

#[test]
fn midnight_beside_another_time_is_a_time() {
    assert_column(
        TIME_STYLE,
        &["0", "0.25"],
        "string",
        &["00:00:00", "06:00:00"],
    );
}

#[test]
fn midnight_beside_an_elapsed_time_is_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let styles = STYLES.replace(r#"numFmtId="22""#, r#"numFmtId="46""#);
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>
           <row r="2"><c r="A2" s="1"><v>0</v></c></row>
           <row r="3"><c r="A3" s="2"><v>1.5</v></c></row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "elapsed", &sheet, Some(&styles), None, None);
    assert_eq!(csv_of(&book), "d\n00:00:00\n36:00:00\n");
}

#[test]
fn serial_zero_with_no_time_in_its_column_stays_the_day_before_1900() {
    assert_column(TIME_STYLE, &["0"], "date", &["1899-12-31"]);
    assert_column(
        DATE_TIME_STYLE,
        &["0", "45306.25"],
        "timestamp",
        &["1899-12-31T00:00:00", "2024-01-15T06:00:00"],
    );
}

#[test]
fn a_real_date_time_is_unchanged() {
    assert_column(
        DATE_TIME_STYLE,
        &["1.25", "45306.5"],
        "timestamp",
        &["1900-01-01T06:00:00", "2024-01-15T12:00:00"],
    );
}

#[test]
fn a_column_mixing_times_and_full_dates_is_text_that_invents_no_date() {
    assert_column(
        DATE_TIME_STYLE,
        &["0.25", "45306", "45306.5", "0"],
        "string",
        &["06:00:00", "2024-01-15", "2024-01-15T12:00:00", "00:00:00"],
    );
}

#[test]
fn typed_targets_store_a_time_only_column_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let book = column(dir.path(), TIME_STYLE, &["0.25", "0.9375"]);
    for to in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Jsonl,
    ] {
        let info = inspect(&convert_to(&book, to), None).unwrap();
        assert_eq!(info.columns[0].ui_type.to_string(), "string", "{to:?}");
        assert_eq!(
            info.sample,
            [
                [Some("06:00:00".to_string())],
                [Some("22:30:00".to_string())]
            ],
            "{to:?}"
        );
    }
}

#[test]
fn a_header_row_of_times_names_its_columns_without_a_date() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" s="1"><v>0</v></c><c r="B1" s="1"><v>0.25</v></c></row>
           <row r="2"><c r="A2"><v>1</v></c><c r="B2"><v>2</v></c></row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "headers", &sheet, Some(STYLES), None, None);
    assert_eq!(csv_of(&book), "00:00:00,06:00:00\n1,2\n");
}
