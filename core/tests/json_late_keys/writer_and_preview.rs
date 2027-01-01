use super::support::*;
use iqleb_core::OutputFormat;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};

#[test]
fn the_writer_api_represents_a_late_key_without_rewriting_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_fixture(
        dir.path(),
        "writer-late-key.jsonl",
        JsonFixtureKind::Lines,
        top_level_row,
    );
    let source_rows = selected_source_rows(&input, JsonFixtureKind::Lines);

    let mut written: Vec<u8> = Vec::new();
    let report = iqleb_core::convert_to_writer(
        &input,
        &output_options(OutputFormat::Json),
        &mut written,
        |_| {},
    )
    .expect("the writer API discovers before it emits");
    assert_eq!(report.rows, TOTAL_ROWS as u64);

    let converted: Vec<Value> = serde_json::from_slice(&written).expect("writer output is JSON");
    assert_values_match_source(&source_rows, &converted, "writer API");
}

#[test]
fn a_late_type_conflict_is_settled_before_the_writer_api_emits_anything() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::new();
    for index in 0..SAMPLE_ROWS {
        text.push_str(&format!("{{\"id\":{index}}}\n"));
    }
    text.push_str(&format!("{{\"id\":\"{LATE_VALUE}\"}}\n"));
    let input = dir.path().join("late-type.jsonl");
    std::fs::write(&input, text).expect("write late-type fixture");

    let mut written: Vec<u8> = Vec::new();
    let report = iqleb_core::convert_to_writer(
        &input,
        &output_options(OutputFormat::Json),
        &mut written,
        |_| {},
    )
    .expect("bytes already emitted cannot be withdrawn, so the conflict is settled first");
    assert_eq!(report.rows, TOTAL_ROWS as u64);

    let converted: Vec<Value> = serde_json::from_slice(&written).expect("writer output is JSON");
    assert_eq!(
        converted.first().and_then(|row| row.get("id")),
        Some(&Value::String("0".to_string())),
        "every row is emitted under the widened type, including the ones before the conflict"
    );
    assert_eq!(
        converted.last().and_then(|row| row.get("id")),
        Some(&Value::String(LATE_VALUE.to_string()))
    );
}

fn preview(input: &Path) -> Value {
    let mut preview = serde_json::to_value(
        iqleb_core::inspect(input, None)
            .unwrap_or_else(|e| panic!("inspect {}: {e}", input.display())),
    )
    .expect("an inspection serializes");
    preview["format"] = Value::Null;
    preview
}

fn assert_previews_alike(
    dir: &Path,
    name: &str,
    encode: impl Fn(&[String]) -> Vec<u8>,
    rows: usize,
    late_record: usize,
    row: fn(usize, bool) -> String,
) -> PathBuf {
    let records: Vec<String> = (0..rows)
        .map(|index| row(index, index + 1 == late_record))
        .collect();
    let lines = dir.join(name);
    std::fs::write(&lines, encode(&records)).expect("write the JSONL records");
    let array = dir.join("previewed.json");
    std::fs::write(&array, format!("[{}]", records.join(","))).expect("write the JSON records");
    assert_eq!(
        preview(&lines),
        preview(&array),
        "{name}: {rows} records, record {late_record} holding {}",
        records[late_record - 1]
    );
    lines
}

#[test]
fn a_jsonl_preview_matches_the_json_preview_of_the_same_records() {
    let dir = tempfile::tempdir().unwrap();
    let late_key: fn(usize, bool) -> String = |index, late| {
        let late = if late { r#","error":"timeout""# } else { "" };
        format!(r#"{{"id":{index},"meta":{{"a":{index}}}{late}}}"#)
    };
    let late_nested_key: fn(usize, bool) -> String = |index, late| {
        let late = if late { r#","b":"timeout""# } else { "" };
        format!(r#"{{"id":{index},"meta":{{"a":{index}{late}}}}}"#)
    };
    let late_type: fn(usize, bool) -> String = |index, late| {
        let id = if late {
            r#""timeout""#.to_string()
        } else {
            index.to_string()
        };
        format!(r#"{{"id":{id},"meta":{{"a":{index}}}}}"#)
    };
    let late_key_beside_a_mixed_column: fn(usize, bool) -> String = |index, late| {
        let mixed = if index % 2 == 0 {
            index.to_string()
        } else {
            format!(r#"{{"x":{index}}}"#)
        };
        let late = if late { r#","error":"timeout""# } else { "" };
        format!(r#"{{"id":{index},"mixed":{mixed}{late}}}"#)
    };

    let lines = |records: &[String]| (records.join("\n") + "\n").into_bytes();

    for late_record in [10_001, 10_501, 16_384] {
        assert_previews_alike(dir.path(), "l.jsonl", lines, 16_500, late_record, late_key);
    }
    for row in [late_nested_key, late_type, late_key_beside_a_mixed_column] {
        assert_previews_alike(dir.path(), "l.jsonl", lines, 12_000, 10_501, row);
    }
    let parallel_sized =
        assert_previews_alike(dir.path(), "l.jsonl", lines, 300_000, 10_501, late_key);
    assert!(std::fs::metadata(parallel_sized).unwrap().len() >= 8 * 1024 * 1024);

    let blank_lines_between = |records: &[String]| (records.join("\n\n") + "\n").into_bytes();
    assert_previews_alike(
        dir.path(),
        "spaced.jsonl",
        blank_lines_between,
        30_000,
        10_501,
        late_key,
    );
    let crlf = |records: &[String]| (records.join("\r\n") + "\r\n").into_bytes();
    assert_previews_alike(dir.path(), "crlf.jsonl", crlf, 12_000, 10_501, late_key);
    let bom = |records: &[String]| [b"\xef\xbb\xbf".as_slice(), &lines(records)].concat();
    assert_previews_alike(dir.path(), "bom.jsonl", bom, 12_000, 10_501, late_key);
    let gzip = |records: &[String]| {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder
            .write_all(&lines(records))
            .expect("gzip the records");
        encoder.finish().expect("finish gzip")
    };
    assert_previews_alike(dir.path(), "l.jsonl.gz", gzip, 12_000, 10_501, late_key);
}
