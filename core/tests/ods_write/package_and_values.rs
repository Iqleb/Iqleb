use super::support::*;
use crate::common::write_file;
use arrow::array::{ArrayRef, Float64Array, UInt64Array};
use iqleb_core::NoteKind;
use serde_json::Value;
use std::io::Read;
use std::sync::Arc;

#[test]
fn the_package_starts_with_a_stored_mimetype_and_lists_every_part() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a,b\n1,x\n");
    let (ods, _) = to_ods(&input);

    let mut archive = zip::ZipArchive::new(std::fs::File::open(&ods).unwrap()).unwrap();
    let first = archive.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    assert_eq!(first.compression(), zip::CompressionMethod::Stored);
    drop(first);
    let mut mimetype = String::new();
    archive
        .by_name("mimetype")
        .unwrap()
        .read_to_string(&mut mimetype)
        .unwrap();
    assert_eq!(mimetype, "application/vnd.oasis.opendocument.spreadsheet");
    let content = part(&ods, "content.xml");
    assert!(content.contains("<table:table-cell table:style-name=\"Hdr\" office:value-type=\"string\"><text:p>a</text:p>"));
    assert!(content.contains("<style:style style:name=\"Hdr\""));
    let manifest = part(&ods, "META-INF/manifest.xml");
    for name in ["content.xml", "styles.xml", "meta.xml"] {
        assert!(manifest.contains(&format!("manifest:full-path=\"{name}\"")));
        part(&ods, name);
    }
}

#[test]
fn values_round_trip_through_the_ods_reader_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        concat!(
            "{\"id\":1,\"price\":1.5,\"name\":\"Zoë\",\"ok\":true}\n",
            "{\"id\":-999999999999999,\"price\":0.1,\"name\":\"שלום עולם\",\"ok\":false}\n",
            "{\"id\":999999999999999,\"price\":-2.25,\"name\":\"مرحبا\",\"ok\":true}\n",
        ),
    );
    let (ods, report) = to_ods(&input);
    assert_eq!(report.rows, 3);
    assert!(report.notes.is_empty(), "{:?}", report.notes);

    let content = part(&ods, "content.xml");
    assert!(content.contains("office:boolean-value=\"true\"><text:p>TRUE</text:p>"));
    assert!(content.contains("office:boolean-value=\"false\"><text:p>FALSE</text:p>"));

    let rows = back_as_rows(&ods);
    let expected: Vec<Value> = std::fs::read_to_string(&input)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows, expected);
}

#[test]
fn integers_past_fifteen_digits_are_text_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        "{\"n\":999999999999999}\n{\"n\":9007199254740993}\n",
    );
    let (ods, report) = to_ods(&input);

    let note = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::NumbersAsText)
        .expect("a numbers-as-text note");
    assert_eq!(note.count, Some(1));
    let content = part(&ods, "content.xml");
    assert!(content.contains("office:value=\"999999999999999\""));
    assert!(content.contains("<text:p>9007199254740993</text:p>"));
    assert!(!content.contains("office:value=\"9007199254740993\""));
}

#[test]
fn dates_and_timestamps_are_typed_cells_with_microseconds() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.csv",
        "d,t\n2024-02-29,2024-02-29 12:34:56.123456\n1900-01-01,2000-01-01 00:00:00\n",
    );
    let (ods, report) = to_ods(&input);
    assert!(report.notes.is_empty(), "{:?}", report.notes);

    let content = part(&ods, "content.xml");
    assert!(content.contains(
        "table:style-name=\"Date\" office:value-type=\"date\" office:date-value=\"2024-02-29\""
    ));
    assert!(content.contains(
        "table:style-name=\"Stamp\" office:value-type=\"date\" office:date-value=\"2024-02-29T12:34:56.123456\""
    ));
    assert!(content.contains("office:date-value=\"2024-02-29T12:34:56.123456\""));
    assert!(content.contains("office:date-value=\"1900-01-01\""));
    assert!(content.contains("office:date-value=\"2000-01-01T00:00:00\""));
}

#[test]
fn null_has_no_value_and_empty_text_is_a_string_cell() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        "{\"a\":\"x\",\"b\":null}\n{\"a\":\"\",\"b\":\"y\"}\n",
    );
    let (ods, report) = to_ods(&input);
    assert!(
        report
            .note_details
            .iter()
            .all(|detail| detail.kind != NoteKind::EmptyStringsAsNull),
        "{:?}",
        report.notes
    );

    let content = part(&ods, "content.xml");
    assert!(content.contains("<table:table-cell/>"));
    assert!(content
        .contains("<table:table-cell office:value-type=\"string\"><text:p/></table:table-cell>"));
}

#[test]
fn consecutive_nulls_collapse_into_one_repeated_cell_and_keep_their_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        "{\"a\":1,\"b\":null,\"c\":null,\"d\":2}\n{\"a\":null,\"b\":null,\"c\":null,\"d\":null}\n{\"a\":3,\"b\":null,\"c\":4,\"d\":5}\n",
    );

    let (ods, _) = to_ods(&input);

    let content = part(&ods, "content.xml");
    assert!(content.contains("<table:table-cell table:number-columns-repeated=\"2\"/>"));
    assert!(content.contains(
        "<table:table-row><table:table-cell office:value-type=\"string\"><text:p/></table:table-cell><table:table-cell table:number-columns-repeated=\"3\"/></table:table-row>"
    ));
    let rows = back_as_rows(&ods);
    assert_eq!(rows[0]["d"], 2);
    assert_eq!(rows[2]["c"], 4);
    assert_eq!(rows[2]["b"], Value::Null);
}

#[test]
fn unsigned_integers_past_fifteen_digits_are_text_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let (ods, report) = from_arrow(
        dir.path(),
        vec![(
            "u",
            Arc::new(UInt64Array::from(vec![1, 9_007_199_254_740_992, u64::MAX])) as ArrayRef,
        )],
    )
    .unwrap();

    let content = part(&ods, "content.xml");
    let note = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::NumbersAsText)
        .expect("a numbers-as-text note");
    assert_eq!(note.count, Some(2));
    assert!(content.contains("<text:p>18446744073709551615</text:p>"));
    assert!(content.contains("<text:p>9007199254740992</text:p>"));
}

#[test]
fn non_finite_floats_are_empty_cells_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let (output, report) = from_arrow(
        dir.path(),
        vec![(
            "x",
            Arc::new(Float64Array::from(vec![
                Some(1.5),
                Some(f64::NAN),
                Some(f64::INFINITY),
                None,
                Some(f64::NEG_INFINITY),
            ])) as ArrayRef,
        )],
    )
    .unwrap();

    let detail = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::NonFiniteEmptied)
        .expect("a non-finite note");
    assert_eq!(detail.count, Some(3));
    assert_eq!(
        part(&output, "content.xml")
            .matches("office:value=")
            .count(),
        1
    );
}

#[test]
fn a_decimal_column_is_written_as_exact_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        "{\"s\":\"12345678901234567890.123456789\"}\n",
    );

    let (ods, _) = to_ods(&input);

    assert_eq!(back_as_rows(&ods)[0]["s"], "12345678901234567890.123456789");
}

#[test]
fn rows_with_only_nulls_survive_even_at_the_end_of_the_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "t.jsonl",
        "{\"a\":1,\"b\":null}\n{\"a\":null,\"b\":null}\n{\"a\":null,\"b\":null}\n",
    );

    let (ods, report) = to_ods(&input);

    assert_eq!(report.rows, 3);
    assert_eq!(back_as_rows(&ods).len(), 3);
}

#[test]
fn every_entry_names_the_unix_host_on_any_build_host() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a,b\n1,x\n");
    let (ods, _) = to_ods(&input);
    crate::common::zip_hosts::assert_every_entry_names_the_unix_host(&ods);
}
