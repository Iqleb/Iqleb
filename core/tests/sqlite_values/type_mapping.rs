use crate::common;
use crate::common::sqlite::{jsonl_rows, write_db, PEOPLE};
use crate::common::{convert_to, inspect};
use iqleb_core::{convert, ConvertOptions, InputFormat, OutputFormat};

#[test]
fn a_table_converts_with_the_types_it_actually_stores() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "people.sqlite", PEOPLE);

    let info = inspect(&db);
    assert_eq!(info.format, InputFormat::Sqlite);
    assert_eq!(
        common::schema_of(&info),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("name".to_string(), "string".to_string()),
            ("height".to_string(), "float".to_string()),
            ("note".to_string(), "string".to_string()),
        ]
    );
    assert_eq!(info.row_count, Some(2));

    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"id": 1, "name": "Amina", "height": 1.62, "note": null}),
            serde_json::json!({"id": 2, "name": "Omar", "height": 1.81, "note": "left-handed"}),
        ]
    );
}

#[test]
fn every_spelling_of_the_extension_reads() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["app.db", "app.sqlite", "app.sqlite3"] {
        let db = write_db(dir.path(), name, PEOPLE);
        assert_eq!(inspect(&db).row_count, Some(2), "{name}");
    }
}

#[test]
fn a_declared_integer_column_holding_text_reads_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "mixed.sqlite",
        "CREATE TABLE readings (id INTEGER, value INTEGER);
         INSERT INTO readings VALUES (1, 42);
         INSERT INTO readings VALUES (2, 'n/a');
         INSERT INTO readings VALUES (3, NULL);",
    );

    let info = inspect(&db);
    assert_eq!(
        common::schema_of(&info),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("value".to_string(), "string".to_string()),
        ]
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"id": 1, "value": "42"}),
            serde_json::json!({"id": 2, "value": "n/a"}),
            serde_json::json!({"id": 3, "value": null}),
        ]
    );
}

#[test]
fn integers_and_reals_promote_to_float_and_blobs_stay_binary() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "amounts.sqlite",
        "CREATE TABLE amounts (amount NUMERIC, payload BLOB);
         INSERT INTO amounts VALUES (3, X'6869');
         INSERT INTO amounts VALUES (2.5, X'FF61');",
    );

    let info = inspect(&db);
    assert_eq!(
        common::schema_of(&info),
        vec![
            ("amount".to_string(), "float".to_string()),
            ("payload".to_string(), "binary".to_string()),
        ]
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"amount": 3.0, "payload": "base64:aGk="}),
            serde_json::json!({"amount": 2.5, "payload": "base64:/2E="}),
        ]
    );
}

#[test]
fn a_mixed_blob_text_integer_column_is_lossless_and_unambiguous() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "mixed.sqlite",
        "CREATE TABLE values_mixed (value);
         INSERT INTO values_mixed VALUES (X'FF');
         INSERT INTO values_mixed VALUES (X'');
         INSERT INTO values_mixed VALUES ('plain');
         INSERT INTO values_mixed VALUES (42);
         INSERT INTO values_mixed VALUES (1.5);
         INSERT INTO values_mixed VALUES (NULL);
         INSERT INTO values_mixed VALUES ('base64:/w==');
         INSERT INTO values_mixed VALUES ('text:literal');",
    );

    assert_eq!(
        common::schema_of(&inspect(&db)),
        vec![("value".to_string(), "string".to_string())]
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"value": "base64:/w=="}),
            serde_json::json!({"value": "base64:"}),
            serde_json::json!({"value": "plain"}),
            serde_json::json!({"value": "42"}),
            serde_json::json!({"value": "1.5"}),
            serde_json::json!({"value": null}),
            serde_json::json!({"value": "text:base64:/w=="}),
            serde_json::json!({"value": "text:text:literal"}),
        ]
    );
}

#[test]
fn a_database_converts_to_every_offered_target() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "people.sqlite", PEOPLE);

    for to in iqleb_core::allowed_outputs(InputFormat::Sqlite) {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let options = ConvertOptions {
            to: *to,
            ..Default::default()
        };
        let report = convert(&db, &output, &options, |_| {}).expect("convert");
        assert_eq!(report.rows, 2, "{to:?}");
        if *to == OutputFormat::Markdown {
            continue;
        }
        iqleb_core::verify_output(
            &db,
            &output,
            *to,
            report.rows,
            None,
            &Default::default(),
            &options.delimited,
        )
        .unwrap_or_else(|e| panic!("verify {to:?}: {e}"));
    }
}

#[test]
fn a_table_larger_than_one_batch_reads_every_row() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "many.sqlite",
        "CREATE TABLE many (id INTEGER, name TEXT);
         WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 20000)
         INSERT INTO many SELECT n, 'row-' || n FROM seq;",
    );

    let info = inspect(&db);
    assert_eq!(info.row_count, None);

    let csv = convert_to(&db, OutputFormat::Csv);
    let text = std::fs::read_to_string(&csv).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 20_001, "header plus every row");
    assert_eq!(lines[1], "1,row-1");
    assert_eq!(lines[20_000], "20000,row-20000");
}

#[test]
fn a_strict_any_column_is_validated_by_value_not_by_declared_type() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "strict-any.sqlite",
        "CREATE TABLE values_mixed (id INTEGER PRIMARY KEY, value ANY) STRICT;
         INSERT INTO values_mixed (value) VALUES (X'FF');
         INSERT INTO values_mixed (value) VALUES (X'');
         INSERT INTO values_mixed (value) VALUES ('plain');
         INSERT INTO values_mixed (value) VALUES (42);
         INSERT INTO values_mixed (value) VALUES (1.5);
         INSERT INTO values_mixed (value) VALUES (NULL);
         INSERT INTO values_mixed (value) VALUES ('base64:/w==');
         INSERT INTO values_mixed (value) VALUES ('text:literal');",
    );

    assert_eq!(
        common::schema_of(&inspect(&db)),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("value".to_string(), "string".to_string()),
        ],
        "a STRICT table's ANY column still needs real value inspection, not its declared type"
    );
    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"id": 1, "value": "base64:/w=="}),
            serde_json::json!({"id": 2, "value": "base64:"}),
            serde_json::json!({"id": 3, "value": "plain"}),
            serde_json::json!({"id": 4, "value": "42"}),
            serde_json::json!({"id": 5, "value": "1.5"}),
            serde_json::json!({"id": 6, "value": null}),
            serde_json::json!({"id": 7, "value": "text:base64:/w=="}),
            serde_json::json!({"id": 8, "value": "text:text:literal"}),
        ]
    );
}
