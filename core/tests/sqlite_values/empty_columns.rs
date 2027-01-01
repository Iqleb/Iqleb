use crate::common;
use crate::common::sqlite::{jsonl_rows, write_db};
use crate::common::{convert_to, inspect};
use iqleb_core::OutputFormat;

#[test]
fn an_empty_table_converts_as_a_table_of_no_rows() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "empty.sqlite",
        "CREATE TABLE blanks (id INTEGER, name TEXT);",
    );

    let info = inspect(&db);
    assert_eq!(info.row_count, Some(0));
    assert_eq!(
        common::schema_of(&info),
        typed(&[("id", "integer"), ("name", "string")])
    );

    let csv = convert_to(&db, OutputFormat::Csv);
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text.lines().collect::<Vec<_>>(), vec!["id,name"]);
    let reread = inspect(&csv);
    assert_eq!(reread.row_count, Some(0));
    assert_eq!(
        common::schema_of(&reread),
        typed(&[("id", "string"), ("name", "string")])
    );

    let parquet = convert_to(&db, OutputFormat::Parquet);
    let reread = inspect(&parquet);
    assert_eq!(reread.row_count, Some(0));
    assert_eq!(reread.columns.len(), 2);
}

fn typed(columns: &[(&str, &str)]) -> Vec<(String, String)> {
    columns
        .iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect()
}

#[test]
fn an_empty_table_takes_the_affinity_of_its_declared_types() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "declared.sqlite",
        "CREATE TABLE empty (id integer, big BIGINT, price real, ratio DOUBLE PRECISION, f FLOAT, name text, label VARCHAR(20), raw blob, ok boolean, amount DECIMAL(10,2), anything);",
    );
    let expected = typed(&[
        ("id", "integer"),
        ("big", "integer"),
        ("price", "float"),
        ("ratio", "float"),
        ("f", "float"),
        ("name", "string"),
        ("label", "string"),
        ("raw", "binary"),
        ("ok", "float"),
        ("amount", "float"),
        ("anything", "string"),
    ]);
    assert_eq!(common::schema_of(&inspect(&db)), expected);
    let parquet = convert_to(&db, OutputFormat::Parquet);
    assert_eq!(common::schema_of(&inspect(&parquet)), expected);
}

#[test]
fn an_all_null_column_takes_the_affinity_of_its_declared_type() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "nulls.sqlite",
        "CREATE TABLE nulls (id integer, price real, raw blob);
         INSERT INTO nulls VALUES (NULL, NULL, NULL);",
    );
    let expected = typed(&[("id", "integer"), ("price", "float"), ("raw", "binary")]);
    assert_eq!(common::schema_of(&inspect(&db)), expected);
    let parquet = convert_to(&db, OutputFormat::Parquet);
    assert_eq!(common::schema_of(&inspect(&parquet)), expected);
    assert_eq!(
        jsonl_rows(&db),
        vec![serde_json::json!({"id": null, "price": null, "raw": null})]
    );
}

#[test]
fn a_column_with_values_keeps_its_value_based_type_whatever_it_declares() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "valued.sqlite",
        "CREATE TABLE t (a integer, b text, c real, d blob);
         INSERT INTO t VALUES ('x', 1, 'y', 2);
         INSERT INTO t VALUES (1, NULL, NULL, NULL);",
    );
    assert_eq!(
        common::schema_of(&inspect(&db)),
        typed(&[
            ("a", "string"),
            ("b", "string"),
            ("c", "string"),
            ("d", "integer"),
        ])
    );
}

#[test]
fn an_all_null_text_column_converts_as_string() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "all-null.sqlite",
        "CREATE TABLE t (id INTEGER, value TEXT);
         INSERT INTO t VALUES (1, NULL);
         INSERT INTO t VALUES (2, NULL);",
    );

    assert_eq!(
        common::schema_of(&inspect(&db)),
        typed(&[("id", "integer"), ("value", "string")])
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"id": 1, "value": null}),
            serde_json::json!({"id": 2, "value": null}),
        ]
    );
}
