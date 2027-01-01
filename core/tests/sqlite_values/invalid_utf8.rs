use crate::common::convert_to;
use crate::common::options::options_for;
use crate::common::sqlite::write_db;
use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

#[test]
fn invalid_utf8_declared_as_sqlite_text_is_rejected_not_repaired() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "invalid-text.sqlite",
        "CREATE TABLE invalid_text (value TEXT);
         INSERT INTO invalid_text VALUES (CAST(X'FF' AS TEXT));",
    );

    let error = iqleb_core::inspect(&db, None)
        .expect_err("invalid SQLite TEXT must not become replacement characters");
    assert_eq!(error.kind(), "value-out-of-range", "{error}");
    assert!(error.to_string().contains("value"), "{error}");
}

fn latin1_customers(create: &str, insert: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "bad.db",
        &format!(
            "{create}
             INSERT INTO customers(id, name, note) VALUES (1, 'ok', 'ok');
             INSERT INTO customers(id, name, note) VALUES (2, 'ok', 'ok');
             {insert}"
        ),
    );
    (dir, db)
}

fn refusal_of(db: &Path) -> (String, String, &'static str) {
    let output = db.with_extension("csv");
    let options = options_for(OutputFormat::Csv);
    let converted = convert(db, &output, &options, |_| {}).unwrap_err();
    let inspected = iqleb_core::inspect(db, None).unwrap_err();
    (
        converted.to_string(),
        inspected.to_string(),
        converted.kind(),
    )
}

#[test]
fn invalid_utf8_text_names_the_table_column_row_byte_and_offset() {
    let (_dir, db) = latin1_customers(
        "CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT, note TEXT);",
        "INSERT INTO customers(id, name, note) VALUES (500, CAST(X'4A6F73E9' AS TEXT), 'x');",
    );

    let (converted, inspected, kind) = refusal_of(&db);

    assert_eq!(kind, "value-out-of-range");
    assert_eq!(converted, inspected);
    for part in [
        "'customers'",
        "'name'",
        "row id 500",
        "isn't valid UTF-8",
        "0xE9",
        "offset 3",
        "doesn't replace bytes",
    ] {
        assert!(converted.contains(part), "{part}: {converted}");
    }
}

#[test]
fn invalid_utf8_text_in_a_table_without_rowid_names_the_row_by_position() {
    let (_dir, db) = latin1_customers(
        "CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT, note TEXT) WITHOUT ROWID;",
        "INSERT INTO customers(id, name, note) VALUES (500, 'x', CAST(X'61FF' AS TEXT));",
    );

    let (converted, inspected, _) = refusal_of(&db);

    assert_eq!(converted, inspected);
    for part in ["'customers'", "'note'", "row 3", "0xFF", "offset 1"] {
        assert!(converted.contains(part), "{part}: {converted}");
    }
    assert!(!converted.contains("row id"), "{converted}");
}

#[test]
fn invalid_utf8_text_names_the_rowid_when_the_primary_key_is_not_the_rowid() {
    let (_dir, db) = latin1_customers(
        "CREATE TABLE customers(id TEXT, name TEXT, note TEXT);",
        "INSERT INTO customers VALUES ('c', CAST(X'C328' AS TEXT), 'x');",
    );

    let (converted, _, _) = refusal_of(&db);

    assert!(converted.contains("row id 3"), "{converted}");
    assert!(converted.contains("0xC3"), "{converted}");
}

#[test]
fn the_row_id_is_the_tables_when_an_index_orders_rows_differently() {
    let rows: String = (3..=32)
        .map(|i| {
            format!(
                "INSERT INTO customers VALUES ({i}, 'z{}', 'ok');",
                (i * 5) % 7
            )
        })
        .collect();
    let (_dir, db) = latin1_customers(
        "CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT, note TEXT);
         CREATE INDEX customers_name ON customers(name);",
        &format!("{rows} INSERT INTO customers VALUES (33, 'a', CAST(X'61FF' AS TEXT));"),
    );

    let (converted, inspected, _) = refusal_of(&db);

    assert_eq!(converted, inspected);
    assert!(converted.contains("row id 33"), "{converted}");
}

#[test]
fn the_row_id_survives_gaps_left_by_deleted_rows() {
    let (_dir, db) = latin1_customers(
        "CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT, note TEXT);",
        "DELETE FROM customers WHERE id = 1;
         INSERT INTO customers VALUES (40, 'x', CAST(X'FF' AS TEXT));",
    );

    let (converted, _, _) = refusal_of(&db);

    assert!(converted.contains("row id 40"), "{converted}");
    assert!(converted.contains("offset 0"), "{converted}");
}

#[test]
fn a_view_over_invalid_text_is_still_refused_as_a_view() {
    let (_dir, db) = latin1_customers(
        "CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT, note TEXT);
         CREATE VIEW names AS SELECT name FROM customers;",
        "INSERT INTO customers VALUES (3, CAST(X'FF' AS TEXT), 'x');",
    );
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(SheetSelector::Name("names".into())),
        ..Default::default()
    };

    let error = convert(&db, &db.with_extension("csv"), &options, |_| {}).unwrap_err();

    assert!(error.to_string().contains("is a view"), "{error}");
}

#[test]
fn valid_utf8_text_and_blobs_still_convert() {
    let (_dir, db) = latin1_customers(
        "CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT, note BLOB);",
        "INSERT INTO customers(id, name, note) VALUES (3, 'José', X'E9');",
    );

    convert_to(&db, OutputFormat::Csv);
}
