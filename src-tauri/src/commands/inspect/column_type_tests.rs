use std::path::Path;

use serde_json::{json, Value};

use super::*;

const ORDERS: &str = "id,qty,when\n1,3,2024-01-05\n2,4,2024-01-06\n3,five,2024-01-07\n";

fn declared(name: &str, contents: &str, dialect: Value, types: Value) -> Result<Value, AppError> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    std::fs::write(&path, contents).expect("write input");
    let dialect: DialectArgs = serde_json::from_value(dialect).expect("dialect");
    let types: Option<Vec<ColumnTypeArg>> = serde_json::from_value(types).expect("column types");
    inspect_declared(
        &KnownInputs::default(),
        &path,
        None,
        dialect.into_options().expect("options"),
        types,
    )
    .map(|inspection| serde_json::to_value(inspection).expect("json"))
}

fn types_of(inspection: &Value) -> Vec<(String, String)> {
    inspection["columns"]
        .as_array()
        .expect("columns")
        .iter()
        .map(|column| {
            (
                column["name"].as_str().expect("name").to_owned(),
                column["type"].as_str().expect("type").to_owned(),
            )
        })
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(name, kind)| ((*name).to_owned(), (*kind).to_owned()))
        .collect()
}

#[test]
fn the_stored_and_the_written_reading_are_the_samples_the_table_views_compare() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/testing/writtenSamples.json");
    let samples: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("read writtenSamples.json"))
            .expect("parse writtenSamples.json");
    for sample in samples.as_array().expect("samples") {
        let csv = sample["csv"].as_str().expect("csv");
        for (reading, dialect) in [
            ("stored", json!({})),
            ("written", json!({ "allStrings": true })),
        ] {
            let inspection = declared("sample.csv", csv, dialect, Value::Null).unwrap();
            assert_eq!(
                inspection["sample"], sample[reading],
                "{} {reading}",
                sample["name"]
            );
        }
    }
}

#[test]
fn an_absent_or_empty_list_reads_the_file_as_before() {
    let plain = declared("orders.csv", ORDERS, json!({}), Value::Null).unwrap();
    let empty = declared("orders.csv", ORDERS, json!({}), json!([])).unwrap();
    assert_eq!(types_of(&plain), types_of(&empty));
    assert_eq!(
        types_of(&plain),
        pairs(&[("id", "integer"), ("qty", "string"), ("when", "date")])
    );
}

#[test]
fn a_column_declared_text_is_text_and_the_others_stay_guessed() {
    let inspection = declared(
        "orders.csv",
        ORDERS,
        json!({}),
        json!([{ "name": "id", "readAs": "text" }]),
    )
    .unwrap();
    assert_eq!(
        types_of(&inspection),
        pairs(&[("id", "string"), ("qty", "string"), ("when", "date")])
    );
    assert_eq!(inspection["sample"][0][0], "1");
    assert_eq!(inspection["noteDetails"], json!([]));
}

#[test]
fn a_declared_type_a_value_does_not_fit_falls_back_to_text_with_one_detail() {
    let inspection = declared(
        "orders.csv",
        ORDERS,
        json!({}),
        json!([{ "name": "qty", "readAs": "int64" }]),
    )
    .unwrap();
    assert_eq!(types_of(&inspection)[1], pairs(&[("qty", "string")])[0]);
    assert_eq!(
        inspection["noteDetails"],
        json!([{ "kind": "declaredTypeFallback", "key": "Int64", "columns": ["qty"], "count": 4 }])
    );
}

#[test]
fn a_declared_type_every_value_fits_is_the_type_the_engine_used() {
    let inspection = declared(
        "orders.tsv",
        "id\twhen\n1\t2024-01-05\n",
        json!({}),
        json!([
            { "name": "id", "readAs": "float64" },
            { "name": "when", "readAs": "timestamp" },
        ]),
    )
    .unwrap();
    assert_eq!(
        types_of(&inspection),
        pairs(&[("id", "float"), ("when", "timestamp")])
    );
}

#[test]
fn a_name_that_is_not_a_column_is_refused_naming_the_column() {
    let refused = declared(
        "orders.csv",
        ORDERS,
        json!({}),
        json!([
            { "name": "id", "readAs": "text" },
            { "name": "total", "readAs": "int64" },
        ]),
    )
    .unwrap_err();
    assert_eq!(refused.kind, "read-failed");
    assert_eq!(refused.fields["column"], "total");
}

#[test]
fn a_list_is_refused_for_an_input_that_is_not_delimited_text() {
    for name in ["orders.json", "orders.parquet", "orders.xlsx"] {
        let refused = declared(
            name,
            "[{\"id\": 1}]",
            json!({}),
            json!([{ "name": "id", "readAs": "text" }]),
        )
        .unwrap_err();
        assert_eq!(refused.kind, "internal", "{name}");
        assert!(refused.message.contains("CSV"), "{}", refused.message);
    }
}

#[test]
fn every_column_as_text_accepts_only_text_entries() {
    let all_text = json!({ "allStrings": true });
    let kept = declared(
        "orders.csv",
        ORDERS,
        all_text.clone(),
        json!([{ "name": "id", "readAs": "text" }]),
    )
    .unwrap();
    assert_eq!(
        types_of(&kept),
        pairs(&[("id", "string"), ("qty", "string"), ("when", "string")])
    );
    let refused = declared(
        "orders.csv",
        ORDERS,
        all_text,
        json!([{ "name": "id", "readAs": "int64" }]),
    )
    .unwrap_err();
    assert_eq!(refused.kind, "internal");
}
