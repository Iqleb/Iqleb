use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::OutputFormat;

#[test]
fn overflowing_scalars_keep_their_literal_text() {
    let dir = tempfile::tempdir().unwrap();
    let wanted = vec![
        serde_json::json!("1E400"),
        serde_json::json!("-1e999"),
        serde_json::json!("2.5"),
        serde_json::json!("1.7976931348623157e308"),
        serde_json::json!("1E+400"),
    ];
    let array = write_file(
        dir.path(),
        "o.json",
        r#"[{"id":1,"v":1E400},{"id":1,"v":-1e999},{"id":1,"v":2.5},{"id":1,"v":1.7976931348623157e308},{"id":1,"v":1E+400}]"#,
    );
    let lines = write_file(
        dir.path(),
        "o.jsonl",
        "{\"id\":1,\"v\":1E400}\n{\"id\":1,\"v\":-1e999}\n{\"id\":1,\"v\":2.5}\n{\"id\":1,\"v\":1.7976931348623157e308}\n{\"id\":1,\"v\":1E+400}\n",
    );
    for input in [&array, &lines] {
        for values in every_route(input) {
            assert_eq!(values, wanted);
        }
    }
}

#[test]
fn overflowing_literals_inside_lists_and_structs_keep_their_text() {
    let dir = tempfile::tempdir().unwrap();
    let list = write_file(dir.path(), "list.json", r#"[{"v":[1e400,-1E999,0.5]}]"#);
    let object = write_file(dir.path(), "object.jsonl", "{\"v\":{\"a\":[1e400]}}\n");
    for values in every_route(&list) {
        assert_eq!(values, vec![serde_json::json!(["1e400", "-1E999", "0.5"])]);
    }
    for values in every_route(&object) {
        assert_eq!(values, vec![serde_json::json!({"a": ["1e400"]})]);
    }
}

#[test]
fn an_overflowing_literal_after_many_records_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = "{\"v\":0.5}\n".repeat(300_000);
    body.push_str("{\"v\":1.5e999}\n");
    let input = write_file(dir.path(), "late.jsonl", body);
    let values = field_values(&jsonl_lines_via_parquet(&input));
    assert_eq!(values.len(), 300_001);
    assert_eq!(values[300_000], serde_json::json!("1.5e999"));
}

#[test]
fn a_huge_integer_or_float_literal_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let integer = "9".repeat(400);
    let float = format!("{}.5", "1".repeat(400));
    let array = write_file(
        dir.path(),
        "big.json",
        format!("[{{\"v\":{integer}}},{{\"v\":-{float}}},{{\"v\":1}}]"),
    );
    let wanted = vec![
        serde_json::json!(integer),
        serde_json::json!(format!("-{float}")),
        serde_json::json!("1"),
    ];
    for values in every_route(&array) {
        assert_eq!(values, wanted);
    }
}

#[test]
fn an_overflowing_literal_is_not_accepted_when_it_is_not_valid_json() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "bad.jsonl", "{\"v\":01e400}\n");
    let out = input.with_extension("out.jsonl");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    assert!(iqleb_core::convert(&input, &out, &options, |_| {}).is_err());
}
