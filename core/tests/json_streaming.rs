use crate::common;

use common::{convert_to, inspect, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, Progress};

fn json_array(bodies: impl Iterator<Item = String>) -> String {
    let mut out = String::from("[");
    for (i, body) in bodies.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&body);
    }
    out.push(']');
    out
}

#[test]
fn multi_batch_array_past_the_sample_converts_fully() {
    const ROWS: usize = 12_500;
    let dir = tempfile::tempdir().unwrap();
    let text = json_array((0..ROWS).map(|i| {
        format!(
            r#"{{"id": {i}, "name": "user_{i}", "flag": {}}}"#,
            i % 2 == 0
        )
    }));
    let input = write_file(dir.path(), "big.json", text);

    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    assert_eq!(info.row_count, Some(ROWS as u64));
    assert_eq!(info.columns[0].name, "id");
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert_eq!(info.columns[2].ui_type.to_string(), "boolean");

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&jsonl).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), ROWS);
    let late: serde_json::Value = serde_json::from_str(lines[11_999]).unwrap();
    assert_eq!(late["id"], serde_json::json!(11_999));
    assert_eq!(late["name"], serde_json::json!("user_11999"));
    assert_eq!(late["flag"], serde_json::json!(false));
}

#[test]
fn pretty_printed_array_with_newlines_and_indentation() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "pretty.json",
        "[\n  {\n    \"id\": 1,\n    \"name\": \"Amina\"\n  },\n  {\n    \"id\": 2,\n    \"name\": \"Omar\"\n  }\n]\n",
    );
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.sample[0][0], Some("1".to_string()));
    assert_eq!(info.sample[1][1], Some("Omar".to_string()));
}

#[test]
fn numbers_bools_nulls_and_missing_keys() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "mixed.json",
        r#"[{"a": 1, "b": true, "c": null}, {"a": 2, "d": 3.5}, {"b": false, "e": "x"}]"#,
    );
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.row_count, Some(3));
    let names: Vec<&str> = info.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c", "d", "e"]);
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert_eq!(info.columns[1].ui_type.to_string(), "boolean");
    assert_eq!(info.columns[3].ui_type.to_string(), "float");
    assert_eq!(info.sample[0][3], None);
    assert_eq!(info.sample[0][2], None);
    assert_eq!(info.sample[2][0], None);
    assert_eq!(info.sample[1][3], Some("3.5".to_string()));
}

#[test]
fn utf8_bom_prefix_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let mut content = vec![0xEF, 0xBB, 0xBF];
    content.extend_from_slice(br#"[{"a": 1}, {"a": 2}, {"a": 3}]"#);
    let input = write_file(dir.path(), "bom.json", content);
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.row_count, Some(3));
    assert_eq!(info.columns[0].name, "a");
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
}

#[test]
fn array_element_that_is_an_array_names_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "arr.json", r#"[["x", "y"]]"#);
    let output = dir.path().join("arr.parquet");
    let err = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap_err();
    assert!(matches!(err, IqlebError::InvalidData { .. }), "got: {err}");
    assert!(
        err.to_string()
            .contains("record 1 is an array rather than an object"),
        "got: {err}"
    );
}

#[test]
fn conversion_progress_is_byte_based_and_completes() {
    const ROWS: usize = 15_000;
    let dir = tempfile::tempdir().unwrap();
    let text = json_array((0..ROWS).map(|i| format!(r#"{{"id": {i}, "name": "user_{i}"}}"#)));
    let input = write_file(dir.path(), "progress.json", text);
    let input_size = std::fs::metadata(&input).unwrap().len();

    let output = dir.path().join("progress.parquet");
    let mut fractions: Vec<f64> = Vec::new();
    let mut last: Option<Progress> = None;
    convert(&input, &output, &ConvertOptions::default(), |p| {
        fractions.push(p.fraction().expect("streaming input has a fraction"));
        last = Some(p);
    })
    .expect("conversion succeeds");

    assert!(
        fractions.windows(2).all(|w| w[0] <= w[1]),
        "progress fractions must not go backwards: {fractions:?}"
    );
    let last = last.expect("progress reported at least once");
    assert_eq!(last.rows, ROWS as u64);
    assert_eq!(
        last.bytes_read,
        Some(input_size * 2),
        "a JSON conversion reads its input twice — a discovery scan then a decode — and says so"
    );
    assert_eq!(last.total_bytes, input_size * 2);
    assert_eq!(last.fraction(), Some(1.0), "progress ends at 100%");
}
