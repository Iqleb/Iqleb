use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::OutputFormat;

fn exact_values(lines: &[String]) -> Vec<serde_json::Value> {
    lines
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["value"].clone())
        .collect()
}

#[test]
fn json_unsafe_integer_beside_a_real_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let wanted = vec![
        serde_json::json!("9007199254740993"),
        serde_json::json!("0.5"),
        serde_json::json!("-9007199254740993"),
    ];
    let array = write_file(
        dir.path(),
        "mixed.json",
        r#"[{"value":9007199254740993},{"value":0.5},{"value":-9007199254740993}]"#,
    );
    assert_eq!(exact_values(&to_jsonl_lines(&array)), wanted);
    assert_eq!(exact_values(&jsonl_lines_via_parquet(&array)), wanted);

    let lines = write_file(
        dir.path(),
        "mixed.jsonl",
        "{\"value\":9007199254740993}\n{\"value\":0.5}\n{\"value\":-9007199254740993}\n",
    );
    assert_eq!(exact_values(&jsonl_lines_via_parquet(&lines)), wanted);
    let arrow = common::convert_to(&lines, OutputFormat::Arrow);
    assert_eq!(exact_values(&to_jsonl_lines(&arrow)), wanted);
}

#[test]
fn json_unsafe_integer_after_the_sample_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = "{\"value\":0.5}\n".repeat(10_000);
    body.push_str("{\"value\":9007199254740993}\n");
    let input = write_file(dir.path(), "late.jsonl", body);
    let values = exact_values(&jsonl_lines_via_parquet(&input));
    assert_eq!(values.len(), 10_001);
    assert_eq!(values[10_000], serde_json::json!("9007199254740993"));
}

#[test]
fn json_integers_beyond_two_to_the_53_stay_numeric_unless_a_real_joins_them() {
    let dir = tempfile::tempdir().unwrap();
    let only_ints = write_file(
        dir.path(),
        "ints.json",
        r#"[{"value":9007199254740993},{"value":2}]"#,
    );
    assert_eq!(
        exact_values(&to_jsonl_lines(&only_ints)),
        vec![
            serde_json::json!(9007199254740993_i64),
            serde_json::json!(2)
        ]
    );
    let small = write_file(
        dir.path(),
        "small.json",
        r#"[{"value":9007199254740992},{"value":0.5}]"#,
    );
    assert_eq!(
        exact_values(&to_jsonl_lines(&small)),
        vec![
            serde_json::json!(9007199254740992.0),
            serde_json::json!(0.5)
        ]
    );
}
