use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{convert, ConvertOptions, CsvOptions, OutputFormat};
use std::fmt::Write as _;

#[test]
fn jsonl_settles_a_late_type_during_discovery_and_verify_passes() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::new();
    for i in 0..SAMPLE {
        writeln!(text, r#"{{"id": {i}}}"#).unwrap();
    }
    writeln!(text, r#"{{"id": "past-the-sample"}}"#).unwrap();
    let input = write_file(dir.path(), "late.jsonl", text);

    let output = dir.path().join("late.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
    assert_eq!(report.rows, SAMPLE as u64 + 1);
    assert!(
        report.notes.is_empty(),
        "no column was widened after the fact: {:?}",
        report.notes
    );
    assert_eq!(
        schema_types(&output),
        vec![("id".to_string(), "string".to_string())]
    );

    iqleb_core::verify_output(
        &input,
        &output,
        OutputFormat::Parquet,
        report.rows,
        None,
        &CsvOptions::default(),
        &Default::default(),
    )
    .expect("verify passes on a discovered schema");
}

#[test]
fn inspect_recovers_wherever_convert_does() {
    if !inspect_reads_past_the_sample() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("keep,late\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i},{i}").unwrap();
    }
    writeln!(text, "{SAMPLE},not-a-number").unwrap();

    let csv = write_file(dir.path(), "late.csv", text.clone());
    let tsv = write_file(dir.path(), "late.tsv", text.replace(',', "\t"));
    let txt = write_file(dir.path(), "late.txt", text);

    for input in [&csv, &tsv, &txt] {
        let info = iqleb_core::inspect(input, None)
            .unwrap_or_else(|e| panic!("inspect {}: {e}", input.display()));
        assert_eq!(
            schema_types(input),
            vec![
                ("keep".to_string(), "integer".to_string()),
                ("late".to_string(), "string".to_string()),
            ],
            "{}",
            input.display()
        );
        assert!(
            info.notes.iter().any(|n| n.contains("'late'")),
            "inspect reports what it widened for {}: {:?}",
            input.display(),
            info.notes
        );
    }
}

#[test]
fn inspect_of_a_wholly_sampled_jsonl_stops_short_of_the_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let mut lines = String::new();
    for i in 0..SAMPLE {
        writeln!(lines, r#"{{"id": {i}}}"#).unwrap();
    }
    writeln!(lines, r#"{{"id": "past-the-sample"}}"#).unwrap();
    let input = write_file(dir.path(), "late.jsonl", lines);

    let info = iqleb_core::inspect(&input, None).expect("inspect must not fail");
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert!(
        info.notes.is_empty(),
        "nothing was widened: {:?}",
        info.notes
    );
    assert_eq!(info.row_count, None, "inspection didn't reach the end");
}

#[test]
fn inspect_of_a_wholly_sampled_json_stops_short_of_the_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let mut array = String::from("[");
    for i in 0..SAMPLE {
        write!(array, r#"{{"id": {i}}},"#).unwrap();
    }
    array.push_str(r#"{"id": "past-the-sample"}]"#);
    let input = write_file(dir.path(), "late.json", array);

    let info = iqleb_core::inspect(&input, None).expect("inspect must not fail");
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert!(
        info.notes.is_empty(),
        "nothing was widened: {:?}",
        info.notes
    );
    assert_eq!(info.row_count, None, "inspection didn't reach the end");

    let output = dir.path().join("late.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
    assert_eq!(report.rows, SAMPLE as u64 + 1);
    assert!(
        report.notes.is_empty(),
        "conversion read the whole input, so the conflict never reached the writer: {:?}",
        report.notes
    );
    assert_eq!(
        schema_types(&output),
        vec![("id".to_string(), "string".to_string())],
        "conversion is the authoritative schema, and it is wider than the preview"
    );
}

#[test]
fn inspect_still_fails_on_an_unrecoverable_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("a,b\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i},{i}").unwrap();
    }
    writeln!(text, "1,2,3,4").unwrap();
    let input = write_file(dir.path(), "ragged.csv", text);

    let err = iqleb_core::inspect(&input, None).unwrap_err();
    assert_eq!(err.kind(), "read-failed", "got: {err}");
}
