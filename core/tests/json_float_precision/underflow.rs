use super::support::*;
use crate::common;
use common::write_file;

#[test]
fn underflowing_scalars_keep_their_literal_text() {
    let dir = tempfile::tempdir().unwrap();
    let wanted = vec![
        serde_json::json!("1e-400"),
        serde_json::json!("-1e-400"),
        serde_json::json!("5e-324"),
        serde_json::json!("0.0"),
    ];
    let array = write_file(
        dir.path(),
        "u.json",
        r#"[{"v":1e-400},{"v":-1e-400},{"v":5e-324},{"v":0.0}]"#,
    );
    let lines = write_file(
        dir.path(),
        "u.jsonl",
        "{\"v\":1e-400}\n{\"v\":-1e-400}\n{\"v\":5e-324}\n{\"v\":0.0}\n",
    );
    for input in [&array, &lines] {
        for values in every_route(input) {
            assert_eq!(values, wanted);
        }
    }
}

#[test]
fn underflowing_literals_inside_lists_and_structs_keep_their_text() {
    let dir = tempfile::tempdir().unwrap();
    let list = write_file(
        dir.path(),
        "list.json",
        r#"[{"v":[1e-400,-1e-400,5e-324]}]"#,
    );
    let object = write_file(dir.path(), "object.jsonl", "{\"v\":{\"a\":[1e-400]}}\n");
    for values in every_route(&list) {
        assert_eq!(
            values,
            vec![serde_json::json!(["1e-400", "-1e-400", "5e-324"])]
        );
    }
    for values in every_route(&object) {
        assert_eq!(values, vec![serde_json::json!({"a": ["1e-400"]})]);
    }
}

#[test]
fn an_underflowing_literal_after_many_records_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = "{\"v\":0.5}\n".repeat(300_000);
    body.push_str("{\"v\":1.5e-999}\n");
    let input = write_file(dir.path(), "late.jsonl", body);
    let values = field_values(&jsonl_lines_via_parquet(&input));
    assert_eq!(values.len(), 300_001);
    assert_eq!(values[300_000], serde_json::json!("1.5e-999"));
}

#[test]
fn zero_significands_with_extreme_exponents_stay_numeric() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "zeros.json",
        r#"[{"v":0e-999},{"v":-0.0},{"v":0.0e400},{"v":0E+999},{"v":null},{"v":5e-324}]"#,
    );
    let values = field_values(&to_jsonl_lines(&input));
    assert_eq!(values.len(), 6);
    assert!(values[4].is_null());
    for value in values.iter().filter(|v| !v.is_null()) {
        assert!(value.is_number(), "{value}");
    }
    assert_eq!(values[5].as_f64(), Some(5e-324));
}
