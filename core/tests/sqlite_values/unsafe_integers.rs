use crate::common;
use crate::common::sqlite::{jsonl_rows, write_db};
use crate::common::{convert_to, inspect};
use iqleb_core::OutputFormat;
use std::path::Path;

fn string_values(path: &Path, to: OutputFormat) -> Vec<Option<String>> {
    let out = convert_to(path, to);
    inspect(&out)
        .sample
        .iter()
        .map(|row| row[0].clone())
        .collect()
}

#[test]
fn an_unsafe_integer_beside_a_real_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "mixed.sqlite",
        "CREATE TABLE readings (value);
         INSERT INTO readings VALUES (9007199254740993);
         INSERT INTO readings VALUES (0.5);
         INSERT INTO readings VALUES (-9007199254740993);",
    );

    assert_eq!(
        common::schema_of(&inspect(&db)),
        vec![("value".to_string(), "string".to_string())]
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"value": "9007199254740993"}),
            serde_json::json!({"value": "0.5"}),
            serde_json::json!({"value": "-9007199254740993"}),
        ]
    );
    for to in [OutputFormat::Parquet, OutputFormat::Arrow] {
        assert_eq!(
            string_values(&db, to),
            vec![
                Some("9007199254740993".to_string()),
                Some("0.5".to_string()),
                Some("-9007199254740993".to_string()),
            ]
        );
    }
}

#[test]
fn an_unsafe_integer_found_late_or_in_a_wide_table_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let mut sql = String::from("CREATE TABLE late (value); BEGIN;");
    for _ in 0..12_000 {
        sql.push_str("INSERT INTO late VALUES (0.5);");
    }
    sql.push_str("INSERT INTO late VALUES (9007199254740993); COMMIT;");
    let late = write_db(dir.path(), "late.sqlite", &sql);
    let rows = jsonl_rows(&late);
    assert_eq!(rows.len(), 12_001);
    assert_eq!(
        rows[12_000],
        serde_json::json!({"value": "9007199254740993"})
    );

    let names: Vec<String> = (0..501).map(|i| format!("c{i}")).collect();
    let wide = write_db(
        dir.path(),
        "wide.sqlite",
        &format!(
            "CREATE TABLE wide ({});
             INSERT INTO wide (c0) VALUES (9007199254740993);
             INSERT INTO wide (c0) VALUES (0.5);",
            names.join(", ")
        ),
    );
    let rows = jsonl_rows(&wide);
    assert_eq!(rows[0]["c0"], serde_json::json!("9007199254740993"));
    assert_eq!(rows[1]["c0"], serde_json::json!("0.5"));
}

#[test]
fn integers_beyond_two_to_the_53_stay_numeric_unless_a_real_joins_them() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "controls.sqlite",
        "CREATE TABLE controls (only_ints, small_mix, edge_mix);
         INSERT INTO controls VALUES (9007199254740993, 2, 9007199254740992);
         INSERT INTO controls VALUES (-9223372036854775808, 0.5, 0.5);
         INSERT INTO controls VALUES (1, 0.5, -9007199254740992);",
    );

    assert_eq!(
        common::schema_of(&inspect(&db)),
        vec![
            ("only_ints".to_string(), "integer".to_string()),
            ("small_mix".to_string(), "float".to_string()),
            ("edge_mix".to_string(), "float".to_string()),
        ]
    );
    let rows = jsonl_rows(&db);
    assert_eq!(
        rows[0]["only_ints"],
        serde_json::json!(9007199254740993_i64)
    );
    assert_eq!(rows[1]["only_ints"], serde_json::json!(i64::MIN));
}
