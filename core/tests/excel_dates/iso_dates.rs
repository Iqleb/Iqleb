use super::super::excel_support::{
    hand_built_sheet, write_hand_built_workbook, write_workbook_with_extras, DATE_AND_TIME_STYLES,
};
use super::support::*;
use crate::common;
use common::convert_to;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use std::path::{Path, PathBuf};

#[test]
fn iso_date_typed_cells_decode_instead_of_failing_as_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>created_at</t></is></c></row>
           <row r="2"><c r="A2" t="d"><v>2024-03-15</v></c></row>
           <row r="3"><c r="A3" t="d"><v>2024-03-15T10:30:00</v></c></row>
           <row r="4"><c r="A4" t="d"><v>   </v></c></row>
           <row r="5"><c r="A5" t="d"><v></v></c></row>
           <row r="6"><c r="A6" t="d"><v>2024-12-31T23:59:59</v></c></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "iso_dates", &xml);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "timestamp");
    assert_eq!(info.row_count, Some(5));
    assert_eq!(info.sample[0][0], Some("2024-03-15T00:00:00".to_string()));
    assert_eq!(info.sample[1][0], Some("2024-03-15T10:30:00".to_string()));
    assert_eq!(info.sample[2][0], None);
    assert_eq!(info.sample[3][0], None);
    assert_eq!(info.sample[4][0], Some("2024-12-31T23:59:59".to_string()));

    let csv = dir.path().join("iso_dates.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(&book, &csv, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 5);
    assert_eq!(
        std::fs::read_to_string(&csv).unwrap(),
        "created_at\n2024-03-15T00:00:00\n2024-03-15T10:30:00\n\"\"\n\"\"\n2024-12-31T23:59:59\n"
    );

    for to in [
        OutputFormat::Parquet,
        OutputFormat::Json,
        OutputFormat::Arrow,
    ] {
        let out = convert_to(&book, to);
        assert_eq!(inspect(&out, None).unwrap().sample, info.sample, "{to:?}");
    }
}

fn iso_shifts(dir: &Path, name: &str) -> PathBuf {
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>shift</t></is></c><c r="B1" t="inlineStr"><is><t>start</t></is></c></row>
           <row r="2"><c r="A2" t="inlineStr"><is><t>early</t></is></c><c r="B2" s="1" t="d"><v>06:00:00</v></c></row>
           <row r="3"><c r="A3" t="inlineStr"><is><t>late</t></is></c><c r="B3" s="1" t="d"><v>22:30:00</v></c></row>"#,
    );
    write_workbook_with_extras(dir, name, &sheet, Some(DATE_AND_TIME_STYLES), None, None)
}

#[test]
fn iso_text_dates_convert_like_the_same_dates_stored_as_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let serial = day_and_start(dir.path(), "serial", "45306", "0.25", false);
    let iso = day_and_start(dir.path(), "iso", "2024-01-15", "06:00:00", true);

    for book in [&serial, &iso] {
        let info = inspect(book, None).unwrap();
        assert_eq!(
            common::schema_of(&info),
            vec![
                ("day".to_string(), "date".to_string()),
                ("start".to_string(), "string".to_string())
            ],
            "{book:?}"
        );
        assert_eq!(csv_of(book), "day,start\n2024-01-15,06:00:00\n", "{book:?}");
    }
}

#[test]
fn iso_midnight_and_zoned_dates_are_dates() {
    let dir = tempfile::tempdir().unwrap();
    for (day, expected) in [
        ("2024-01-15T00:00:00", "2024-01-15"),
        ("2024-01-15Z", "2024-01-15"),
        ("2024-01-15+02:00", "2024-01-15"),
        ("2024-01-15T00:00:00Z", "2024-01-15"),
    ] {
        let book = day_and_start(dir.path(), "zoned", day, "06:00:00", true);
        let info = inspect(&book, None).unwrap();
        assert_eq!(info.columns[0].ui_type.to_string(), "date", "{day}");
        assert_eq!(csv_of(&book), format!("day,start\n{expected},06:00:00\n"));
    }
}

#[test]
fn time_only_iso_cells_read_like_time_only_serial_cells() {
    let dir = tempfile::tempdir().unwrap();
    let default = serial_shifts(dir.path(), "shifts_default", None);
    let iso = iso_shifts(dir.path(), "shifts_iso");

    assert_eq!(
        csv_of(&default),
        "shift,start\nearly,06:00:00\nlate,22:30:00\n"
    );
    assert_eq!(csv_of(&iso), csv_of(&default));
    let (default_info, iso_info) = (
        inspect(&default, None).unwrap(),
        inspect(&iso, None).unwrap(),
    );
    assert_eq!(
        common::schema_of(&iso_info),
        common::schema_of(&default_info)
    );
    assert_eq!(iso_info.sample, default_info.sample);
}

#[test]
fn iso_offset_timestamps_landing_on_utc_midnight_stay_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>when</t></is></c></row>
           <row r="2"><c r="A2" t="d"><v>2024-01-15T02:00:00+02:00</v></c></row>
           <row r="3"><c r="A3" t="d"><v>2024-01-14T20:00:00-04:00</v></c></row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "offsets", &sheet, None, None, None);
    let info = inspect(&book, None).unwrap();
    assert_eq!(
        common::schema_of(&info),
        vec![("when".to_string(), "timestamp".to_string())]
    );
    assert_eq!(
        csv_of(&book),
        "when\n2024-01-15T00:00:00\n2024-01-15T00:00:00\n"
    );
}

#[test]
fn iso_date_times_beside_a_time_are_normalized_and_unreadable_text_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>when</t></is></c></row>
           <row r="2"><c r="A2" t="d"><v>06:00:00</v></c></row>
           <row r="3"><c r="A3" t="d"><v>2024-01-15T10:30:00+05:30</v></c></row>
           <row r="4"><c r="A4" t="d"><v>2024-01-15T12:00:00Z</v></c></row>
           <row r="5"><c r="A5" t="d"><v>2024-01-15T10:30:60</v></c></row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "mixed_iso", &sheet, None, None, None);
    assert_eq!(
        csv_of(&book),
        "when\n06:00:00\n2024-01-15T05:00:00\n2024-01-15T12:00:00\n2024-01-15T10:30:60\n"
    );
}
