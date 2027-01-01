use crate::common::inspect;
use crate::common::sqlite::{jsonl_rows, write_db};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

fn with_unknown_collation(dir: &Path, table_sql: &str, insert_sql: &str) -> PathBuf {
    let db = write_db(dir, "collated.db", &format!("{table_sql}{insert_sql}"));
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "PRAGMA writable_schema = 1;
         UPDATE sqlite_master SET sql = replace(sql, 'NOCASE', 'LOCALIZED') WHERE type = 'table';",
    )
    .unwrap();
    conn.close().unwrap();
    db
}

fn collated_columns(count: usize) -> (String, String) {
    let mut names = vec!["_id INTEGER PRIMARY KEY".to_string()];
    names.push("display_name TEXT COLLATE NOCASE".to_string());
    names.push("height REAL COLLATE NOCASE".to_string());
    names.push("raw BLOB COLLATE NOCASE".to_string());
    names.push("n INTEGER COLLATE NOCASE".to_string());
    names.extend((0..count - 5).map(|i| format!("pad{i} INTEGER")));
    let values = ["1", "'Zed'", "1.5", "x'00ff'", "5"]
        .into_iter()
        .map(str::to_string)
        .chain((0..count - 5).map(|_| "7".to_string()))
        .collect::<Vec<_>>();
    (
        format!("CREATE TABLE contacts ({});", names.join(", ")),
        format!("INSERT INTO contacts VALUES ({});", values.join(", ")),
    )
}

#[test]
fn a_column_with_an_unknown_collation_converts_in_the_probe_path() {
    let dir = tempfile::tempdir().unwrap();
    let (table_sql, insert_sql) = collated_columns(5);
    let db = with_unknown_collation(dir.path(), &table_sql, &insert_sql);

    assert_eq!(inspect(&db).row_count, Some(1));
    assert_eq!(
        jsonl_rows(&db),
        vec![serde_json::json!({
            "_id": 1, "display_name": "Zed", "height": 1.5, "raw": "base64:AP8=", "n": 5
        })]
    );
}

#[test]
fn a_column_with_an_unknown_collation_converts_in_the_streaming_path() {
    let dir = tempfile::tempdir().unwrap();
    let (table_sql, insert_sql) = collated_columns(501);
    let db = with_unknown_collation(dir.path(), &table_sql, &insert_sql);

    assert_eq!(inspect(&db).row_count, Some(1));
    let rows = jsonl_rows(&db);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["display_name"], "Zed");
    assert_eq!(rows[0]["n"], 5);
    assert_eq!(rows[0]["pad495"], 7);
}

#[test]
fn a_column_with_a_built_in_collation_keeps_converting() {
    let dir = tempfile::tempdir().unwrap();
    let (table_sql, insert_sql) = collated_columns(5);
    let db = write_db(
        dir.path(),
        "builtin.db",
        &format!("{table_sql}{insert_sql}"),
    );

    assert_eq!(
        jsonl_rows(&db),
        vec![serde_json::json!({
            "_id": 1, "display_name": "Zed", "height": 1.5, "raw": "base64:AP8=", "n": 5
        })]
    );
}
