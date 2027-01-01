use super::support::{convert_ok, rows, write, BINARY_FORMATS};
use crate::common::options::options_for;
use iqleb_core::OutputFormat;
use serde_json::{json, Value};

const SHARED_TYPES: &str = concat!(
    r#"{"id":1,"name":"alpha","ratio":1.5,"ok":true,"nothing":null,"tags":["a","b"],"nested":{"k":1,"deep":{"x":[1,2]}}}"#,
    "\n",
    r#"{"id":-9223372036854775808,"name":"","ratio":-0.25,"ok":false,"nothing":null,"tags":[],"nested":{"k":2,"deep":{"x":[3]}}}"#,
    "\n",
    r#"{"id":9223372036854775807,"name":"unicode ☃ é","ratio":1e300,"ok":true,"nothing":null,"tags":["c"],"nested":{"k":3,"deep":{"x":[]}}}"#,
    "\n",
);

fn expected() -> Vec<Value> {
    SHARED_TYPES
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn jsonl_survives_each_binary_format_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "shared.jsonl", SHARED_TYPES.as_bytes());
    for to in BINARY_FORMATS {
        let encoded = convert_ok(&input, to);
        assert_eq!(rows(&encoded), expected(), "JSONL -> {to:?} -> JSONL");
    }
}

#[test]
fn json_arrays_survive_each_binary_format_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("[{}]", SHARED_TYPES.lines().collect::<Vec<_>>().join(","));
    let input = write(dir.path(), "shared.json", text.as_bytes());
    for to in BINARY_FORMATS {
        let encoded = convert_ok(&input, to);
        assert_eq!(rows(&encoded), expected(), "JSON -> {to:?} -> JSONL");
    }
}

#[test]
fn column_order_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "order.jsonl",
        br#"{"zulu":1,"alpha":2,"mike":3}"#,
    );
    for to in BINARY_FORMATS {
        let encoded = convert_ok(&input, to);
        let text = std::fs::read_to_string(convert_ok(&encoded, OutputFormat::Jsonl)).unwrap();
        assert_eq!(text.trim(), r#"{"zulu":1,"alpha":2,"mike":3}"#, "{to:?}");
    }
}

#[test]
fn binary_formats_convert_into_each_other_without_loss() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "shared.jsonl", SHARED_TYPES.as_bytes());
    let mut current = convert_ok(&input, OutputFormat::Msgpack);
    for to in [
        OutputFormat::Bson,
        OutputFormat::Cbor,
        OutputFormat::Msgpack,
        OutputFormat::Cbor,
        OutputFormat::Bson,
    ] {
        current = convert_ok(&current, to);
    }
    assert_eq!(rows(&current), expected());
}

#[test]
fn a_late_missing_member_is_read_as_null() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "ragged.jsonl",
        b"{\"a\":1,\"b\":\"x\"}\n{\"a\":2}\n",
    );
    for to in BINARY_FORMATS {
        let encoded = convert_ok(&input, to);
        assert_eq!(
            rows(&encoded),
            vec![json!({"a":1,"b":"x"}), json!({"a":2,"b":null})],
            "{to:?}"
        );
    }
}

#[test]
fn columns_are_not_stored_for_an_empty_table_so_the_note_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "empty.csv", b"a,b\n");
    for to in BINARY_FORMATS {
        let output = input.with_extension(format!("out.{}", to.extension()));
        let options = options_for(to);
        let report = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
        assert!(
            report.notes.iter().any(|note| note.contains("no rows")),
            "{to:?}: {:?}",
            report.notes
        );
    }
}
