use crate::common;

use common::write_file;
use iqleb_core::{
    convert, convert_to_writer, ConvertOptions, ConvertReport, NoteDetail, NoteKind, OutputFormat,
};
use serde_json::json;
use std::path::Path;

const FLAT: [OutputFormat; 5] = [
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::DelimitedText,
    OutputFormat::Xlsx,
];

const MIXED: &str = "{\"id\":1,\"v\":\"\"}\n{\"id\":2,\"v\":null}\n{\"id\":3,\"v\":\"kept\"}\n";

fn run(input: &Path, to: OutputFormat) -> ConvertReport {
    let output = input.with_file_name(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).expect("conversion should succeed")
}

fn loss(columns: &[&str], count: u64) -> NoteDetail {
    NoteDetail {
        columns: columns.iter().map(|c| c.to_string()).collect(),
        count: Some(count),
        ..NoteDetail::new(NoteKind::EmptyStringsAsNull)
    }
}

fn assert_lossless(report: &ConvertReport) {
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert!(report.note_details.is_empty(), "{:?}", report.note_details);
}

#[test]
fn flat_cell_formats_report_collapsed_empty_strings() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "empty.jsonl", MIXED);
    for to in FLAT {
        let report = run(&input, to);
        assert_eq!(report.rows, 3, "{to}");
        assert_eq!(report.note_details, [loss(&["v"], 1)], "{to}");
        assert_eq!(report.notes.len(), 1, "{to}: {:?}", report.notes);
        assert!(report.notes[0].contains("'v'"), "{to}: {:?}", report.notes);
    }
}

#[test]
fn the_note_counts_every_column_and_row_with_an_empty_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "two.jsonl",
        "{\"a\":\"\",\"b\":\"\",\"c\":\"x\"}\n{\"a\":\"\",\"b\":null,\"c\":\"y\"}\n",
    );
    let report = run(&input, OutputFormat::Csv);
    assert_eq!(report.note_details, [loss(&["a", "b"], 3)]);
    assert_eq!(
        report.notes,
        ["Wrote 3 empty strings as empty cells in 'a' (2), 'b' (1); this format cannot tell them from null, so they read back as null."]
    );
}

#[test]
fn an_empty_string_after_the_first_batch_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = String::new();
    for id in 0..20_000 {
        let value = if id == 19_999 { "" } else { "text" };
        rows.push_str(&format!("{{\"id\":{id},\"v\":\"{value}\"}}\n"));
    }
    let input = write_file(dir.path(), "late.jsonl", rows);
    for to in [OutputFormat::Csv, OutputFormat::Xlsx] {
        let report = run(&input, to);
        assert_eq!(report.rows, 20_000, "{to}");
        assert_eq!(report.note_details, [loss(&["v"], 1)], "{to}");
    }
}

#[test]
fn the_streaming_writer_reports_collapsed_empty_strings() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "empty.jsonl", MIXED);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let mut out = Vec::new();
    let report = convert_to_writer(&input, &options, &mut out, |_| {}).unwrap();
    assert_eq!(report.note_details, [loss(&["v"], 1)]);
}

#[test]
fn nulls_and_ordinary_text_are_not_reported() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "clean.jsonl",
        "{\"id\":1,\"v\":null,\"w\":\"a\"}\n{\"id\":2,\"v\":null,\"w\":\" \"}\n",
    );
    for to in FLAT {
        assert_lossless(&run(&input, to));
    }
}

#[test]
fn empty_strings_inside_a_nested_object_are_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.jsonl",
        "{\"id\":1,\"o\":{\"n\":null,\"w\":\"\"}}\n{\"id\":2,\"o\":{\"n\":1,\"w\":\"x\"}}\n",
    );
    for to in FLAT {
        assert_lossless(&run(&input, to));
    }
}

#[test]
fn nested_formats_keep_the_empty_string_and_report_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let lines_input = write_file(dir.path(), "empty.jsonl", MIXED);
    let array_input = write_file(
        dir.path(),
        "empty.json",
        r#"[{"id":1,"v":""},{"id":2,"v":null},{"id":3,"v":"kept"}]"#,
    );
    for to in [
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Arrow,
        OutputFormat::Parquet,
    ] {
        let input = if to == OutputFormat::Jsonl {
            &array_input
        } else {
            &lines_input
        };
        assert_lossless(&run(input, to));
        let written = input.with_file_name(format!("out.{}", to.extension()));
        let rows: Vec<serde_json::Value> = match to {
            OutputFormat::Json => {
                serde_json::from_str(&std::fs::read_to_string(&written).unwrap()).unwrap()
            }
            OutputFormat::Jsonl => lines(&written),
            _ => {
                run(&written, OutputFormat::Jsonl);
                lines(&written.with_file_name("out.jsonl"))
            }
        };
        let values: Vec<_> = rows.iter().map(|row| row["v"].clone()).collect();
        assert_eq!(values, [json!(""), json!(null), json!("kept")], "{to}");
    }
}

fn lines(path: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn the_note_uses_the_singular_for_one_empty_string() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "one.jsonl", MIXED);
    let report = run(&input, OutputFormat::Csv);
    assert_eq!(
        report.notes,
        ["Wrote 1 empty string as empty cells in 'v' (1); this format cannot tell them from null, so they read back as null."]
    );
}

#[test]
fn the_note_uses_the_plural_with_single_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "two.jsonl", "{\"v\":\"\"}\n{\"v\":\"\"}\n");
    let report = run(&input, OutputFormat::Csv);
    assert_eq!(
        report.notes,
        ["Wrote 2 empty strings as empty cells in 'v' (2); this format cannot tell them from null, so they read back as null."]
    );
}
