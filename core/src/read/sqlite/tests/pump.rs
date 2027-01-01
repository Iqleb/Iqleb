use super::*;
use crate::read::guard::{MAX_RESOLVED_TEXT_RATIO, TEST_FLOOR};
use arrow::datatypes::{DataType, Field, Schema};

fn failed_pump(
    path: &Path,
    rows: &str,
    fields: &[&str],
    cancellation: &ConversionCancellation,
) -> (IqlebError, usize) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE t (x INTEGER); INSERT INTO t VALUES {rows};"
    ))
    .unwrap();
    let fields: Vec<Field> = fields
        .iter()
        .map(|name| Field::new(*name, DataType::Int64, true))
        .collect();
    let mut emitted = 0;
    let error = pump(
        &conn,
        Scan {
            table: "t",
            bound: None,
        },
        &std::sync::Arc::new(Schema::new(fields)),
        &[ClassMask(ClassMask::INTEGER)],
        &mut |_, _| {
            emitted += 1;
            Ok(true)
        },
        &Budget::for_conversion(path),
        cancellation,
    )
    .unwrap_err();
    (error, emitted)
}

#[test]
fn pump_record_batch_error_preserves_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let (err, _) = failed_pump(&path, "(1)", &["x", "y"], &ConversionCancellation::new());
    match &err {
        IqlebError::ReadFailed { path: err_path, .. } => {
            assert_eq!(err_path, &path.display().to_string());
            assert!(err.to_string().contains(&path.display().to_string()));
        }
        other => panic!("expected ReadFailed, got {other:?}"),
    }
}

#[test]
fn a_cancelled_pump_stops_before_stepping_another_batch() {
    let dir = tempfile::tempdir().unwrap();
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let (err, emitted) = failed_pump(
        &dir.path().join("test.sqlite"),
        "(1), (2)",
        &["x"],
        &cancellation,
    );
    assert_eq!(err.kind(), "cancelled");
    assert_eq!(
        emitted, 0,
        "a cancelled pump must not step a row into a batch"
    );
}

fn copied_by_a_generated_column(rows: usize) -> (u64, u64, Option<IqlebError>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE t (x TEXT AS (printf('%.*c', 20000, 'x')), y INTEGER);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {rows})
         INSERT INTO t (y) SELECT 1 FROM n;"
    ))
    .unwrap();
    let schema = Schema::new(vec![
        Field::new("x", DataType::Utf8, true),
        Field::new("y", DataType::Int64, true),
    ]);
    let mut copied = 0;
    let result = pump(
        &conn,
        Scan {
            table: "t",
            bound: None,
        },
        &std::sync::Arc::new(schema),
        &[ClassMask(ClassMask::TEXT), ClassMask(ClassMask::INTEGER)],
        &mut |batch, _| {
            copied += batch.column(0).get_array_memory_size() as u64;
            Ok(true)
        },
        &Budget::for_conversion(&path),
        &ConversionCancellation::new(),
    );
    let stored = std::fs::metadata(&path).unwrap().len();
    (copied, stored, result.err())
}

#[test]
fn the_text_of_a_table_is_bounded() {
    TEST_FLOOR.with(|floor| floor.set(Some(1 << 20)));
    let (_, _, few) = copied_by_a_generated_column(50);
    assert!(few.is_none(), "{few:?}");
    for rows in [2_000, 16_000] {
        let (copied, stored, error) = copied_by_a_generated_column(rows);
        assert!(matches!(error, Some(IqlebError::DecompressionBomb { .. })));
        assert!(copied <= 2 * MAX_RESOLVED_TEXT_RATIO * stored, "{copied}");
    }
}
