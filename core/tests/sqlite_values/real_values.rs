use crate::common::convert_to;
use crate::common::sqlite::{jsonl_rows, write_db};
use iqleb_core::OutputFormat;
use rusqlite::Connection;
use std::path::Path;

fn column_strings(db: &Path) -> Vec<Option<String>> {
    jsonl_rows(db)
        .iter()
        .map(|row| row["a"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn a_real_in_a_text_column_keeps_its_float_notation() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "mixed_real.db",
        "CREATE TABLE m(a);
         INSERT INTO m VALUES (1.0), (1e22), (0.1), (5e-324), (1), ('n/a');",
    );

    assert_eq!(
        column_strings(&db),
        ["1.0", "1e22", "0.1", "5e-324", "1", "n/a"].map(|text| Some(text.to_string()))
    );
}

#[test]
fn an_all_real_column_is_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "real.db",
        "CREATE TABLE n(a REAL);
         INSERT INTO n VALUES (1.0), (1e22), (0.1), (5e-324);",
    );

    assert_eq!(
        jsonl_rows(&db),
        vec![
            serde_json::json!({"a": 1.0}),
            serde_json::json!({"a": 1e22}),
            serde_json::json!({"a": 0.1}),
            serde_json::json!({"a": 5e-324}),
        ]
    );
    let csv = std::fs::read_to_string(convert_to(&db, OutputFormat::Csv)).unwrap();
    assert_eq!(
        csv.lines().collect::<Vec<_>>(),
        ["a", "1.0", "1e22", "0.1", "5e-324"]
    );
}

#[test]
fn promoted_reals_round_trip_to_identical_bits_in_shortest_form() {
    let reals = [
        -0.0,
        1.0,
        -1.0,
        0.1 + 0.2,
        0.1,
        1e22,
        1e308,
        f64::MAX,
        f64::MIN_POSITIVE,
        5e-324,
        123456789.125,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reals.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE m(a); INSERT INTO m VALUES ('n/a');")
        .unwrap();
    for real in reals {
        conn.execute("INSERT INTO m VALUES (?1)", [real]).unwrap();
    }
    conn.close().unwrap();

    let cells = column_strings(&path);
    assert_eq!(cells[0].as_deref(), Some("n/a"));
    let parsed: Vec<f64> = cells[1..]
        .iter()
        .map(|cell| cell.as_deref().unwrap().parse().unwrap())
        .collect();
    for (real, parsed) in reals.iter().zip(&parsed) {
        assert_eq!(real.to_bits(), parsed.to_bits());
    }
    assert_eq!(
        cells[1..8]
            .iter()
            .map(|c| c.as_deref().unwrap())
            .collect::<Vec<_>>(),
        [
            "-0.0",
            "1.0",
            "-1.0",
            "0.30000000000000004",
            "0.1",
            "1e22",
            "1e308"
        ]
    );
    assert_eq!(cells[8].as_deref(), Some("1.7976931348623157e308"));
    assert_eq!(cells[10].as_deref(), Some("5e-324"));
}

#[test]
fn a_real_beside_a_blob_is_written_with_float_notation() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "real_blob.db",
        "CREATE TABLE m(a);
         INSERT INTO m VALUES (X'FF'), (1.0), (1e22), (1);",
    );

    assert_eq!(
        column_strings(&db),
        ["base64:/w==", "1.0", "1e22", "1"].map(|text| Some(text.to_string()))
    );
}

#[test]
fn a_real_in_a_text_column_of_a_later_batch_keeps_its_float_notation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("late.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE m(a);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000)
         INSERT INTO m SELECT 1.0 FROM n;
         INSERT INTO m VALUES ('n/a');",
    )
    .unwrap();
    conn.close().unwrap();

    let cells = column_strings(&path);
    assert_eq!(cells.len(), 20001);
    assert!(cells[..20000].iter().all(|c| c.as_deref() == Some("1.0")));
    assert_eq!(cells[20000].as_deref(), Some("n/a"));
}
