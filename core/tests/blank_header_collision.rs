use crate::common;

use common::{inspect, write_file};
use iqleb_core::{
    convert, convert_to_writer, ConvertOptions, DelimitedOutputOptions, NoteDetail, NoteKind,
    OutputFormat,
};
use std::path::Path;

const FLAT: [OutputFormat; 6] = [
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::DelimitedText,
    OutputFormat::Xlsx,
    OutputFormat::Ods,
];

fn input_named(dir: &Path, names: &[&str]) -> std::path::PathBuf {
    let row = names
        .iter()
        .map(|name| format!("{}:1", serde_json::to_string(name).unwrap()))
        .collect::<Vec<_>>()
        .join(",");
    write_file(dir, "in.jsonl", format!("{{{row}}}\n"))
}

fn options(to: OutputFormat, header: bool) -> ConvertOptions {
    ConvertOptions {
        to,
        delimited: DelimitedOutputOptions {
            header,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn renamed(columns: &[&str]) -> NoteDetail {
    NoteDetail {
        columns: columns.iter().map(|c| c.to_string()).collect(),
        count: Some(columns.len() as u64),
        ..NoteDetail::new(NoteKind::BlankHeaderRenamed)
    }
}

fn written_names(output: &Path) -> Vec<String> {
    inspect(output)
        .columns
        .into_iter()
        .map(|c| c.name)
        .collect()
}

#[test]
fn a_blank_name_beside_its_generated_name_is_written_so_the_file_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_named(dir.path(), &["column_2", "", "x"]);
    for to in FLAT {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let report = convert(&input, &output, &options(to, true), |_| {}).unwrap();
        assert_eq!(
            written_names(&output),
            ["column_2", "column_3", "x"],
            "{to}"
        );
        assert_eq!(report.note_details, [renamed(&["column_3"])], "{to}");
        assert_eq!(report.notes.len(), 1, "{to}: {:?}", report.notes);
        assert!(
            report.notes[0].contains("column_3"),
            "{to}: {:?}",
            report.notes
        );
        let again = dir.path().join(format!("again-{}.jsonl", to.extension()));
        convert(&output, &again, &options(OutputFormat::Jsonl, true), |_| {}).unwrap();
    }
}

#[test]
fn the_replacement_is_the_first_free_column_name_after_the_blank_position() {
    let cases: [(&[&str], &[&str], &str); 5] = [
        (&["", "column_1"], &["column_2", "column_1"], "column_2"),
        (
            &["", "a", "column_1"],
            &["column_2", "a", "column_1"],
            "column_2",
        ),
        (
            &["column_2", "", "\t"],
            &["column_2", "column_4", "column_3"],
            "column_4",
        ),
        (
            &["a", "b", "c", "d", "e", "f", "g", "h", "i", "", "column_10"],
            &[
                "a",
                "b",
                "c",
                "d",
                "e",
                "f",
                "g",
                "h",
                "i",
                "column_11",
                "column_10",
            ],
            "column_11",
        ),
        (
            &["column_2", " ", "column_3"],
            &["column_2", "column_4", "column_3"],
            "column_4",
        ),
    ];
    for (names, expected, replacement) in cases {
        let dir = tempfile::tempdir().unwrap();
        let input = input_named(dir.path(), names);
        for to in FLAT {
            let output = dir.path().join(format!("out.{}", to.extension()));
            let report = convert(&input, &output, &options(to, true), |_| {}).unwrap();
            assert_eq!(written_names(&output), expected, "{names:?} {to}");
            assert_eq!(
                report.note_details,
                [renamed(&[replacement])],
                "{names:?} {to}"
            );
        }
    }
}

#[test]
fn names_that_do_not_collide_are_written_as_before_with_no_note() {
    let cases: [&[&str]; 6] = [
        &["column_02", ""],
        &["COLUMN_2", ""],
        &["column_2 ", ""],
        &[" ", "column_2"],
        &["column_1", "column_2", "", "column_4"],
        &["a", "", "b"],
    ];
    for names in cases {
        let dir = tempfile::tempdir().unwrap();
        let input = input_named(dir.path(), names);
        for to in FLAT {
            let output = dir.path().join(format!("out.{}", to.extension()));
            let report = convert(&input, &output, &options(to, true), |_| {}).unwrap();
            assert!(
                report.notes.is_empty(),
                "{names:?} {to}: {:?}",
                report.notes
            );
            assert!(report.note_details.is_empty(), "{names:?} {to}");
            assert_eq!(written_names(&output).len(), names.len(), "{names:?} {to}");
        }
    }
}

#[test]
fn a_colliding_blank_name_is_kept_by_the_formats_that_hold_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_named(dir.path(), &["column_2", "", "x"]);
    for to in [
        OutputFormat::Json,
        OutputFormat::Parquet,
        OutputFormat::Arrow,
    ] {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let report = convert(&input, &output, &options(to, true), |_| {}).unwrap();
        assert!(report.note_details.is_empty(), "{to}");
        if to == OutputFormat::Json {
            let rows: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&output).unwrap()).unwrap();
            assert!(rows[0].get("").is_some(), "{rows}");
        } else {
            assert_eq!(written_names(&output), ["column_2", "", "x"], "{to}");
        }
    }
}

#[test]
fn a_file_without_a_header_row_keeps_its_data_and_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_named(dir.path(), &["column_2", "", "x"]);
    let output = dir.path().join("out.csv");
    let report = convert(&input, &output, &options(OutputFormat::Csv, false), |_| {}).unwrap();
    assert!(report.note_details.is_empty());
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "1,1,1\n");
}

#[test]
fn standard_output_gets_the_same_header_and_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_named(dir.path(), &["column_2", "", "x"]);
    let mut out = Vec::new();
    let report =
        convert_to_writer(&input, &options(OutputFormat::Csv, true), &mut out, |_| {}).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "column_2,column_3,x\n1,1,1\n"
    );
    assert_eq!(report.note_details, [renamed(&["column_3"])]);
}
