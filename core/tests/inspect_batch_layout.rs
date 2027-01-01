use crate::common;

use arrow::array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use arrow::ipc::writer::FileWriter;
use orc_rust::ArrowWriterBuilder;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("i", DataType::Int64, true),
        Field::new("s", DataType::Utf8, true),
    ]))
}

fn chunk(from: i64, to: i64) -> RecordBatch {
    let ids: ArrayRef = Arc::new(Int64Array::from_iter_values(from..to));
    let names: ArrayRef = Arc::new(StringArray::from_iter((from..to).map(|i| {
        if i % 4 == 0 {
            None
        } else {
            Some(i.to_string())
        }
    })));
    RecordBatch::try_new(schema(), vec![ids, names]).expect("batch")
}

fn write_arrow(path: &Path, rows: i64, per_batch: i64) {
    let mut writer = FileWriter::try_new(File::create(path).expect("create"), &schema()).unwrap();
    let mut from = 0;
    while from < rows {
        let to = (from + per_batch).min(rows);
        writer.write(&chunk(from, to)).expect("write");
        from = to;
    }
    writer.finish().expect("finish");
}

fn write_orc(path: &Path, rows: i64, per_stripe: i64) {
    let mut writer = ArrowWriterBuilder::new(File::create(path).expect("create"), schema())
        .with_batch_size(per_stripe as usize)
        .with_stripe_byte_size(1)
        .try_build()
        .expect("writer");
    let mut from = 0;
    while from < rows {
        let to = (from + per_stripe).min(rows);
        writer.write(&chunk(from, to)).expect("write");
        from = to;
    }
    writer.close().expect("close");
}

fn report(path: &Path) -> serde_json::Value {
    let info = common::inspect(path);
    serde_json::json!({
        "rowCount": info.row_count,
        "statsScope": info.stats_scope,
        "columns": info.columns,
    })
}

#[test]
fn small_arrow_batches_report_the_statistics_of_one_batch() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.arrow");
    let whole = dir.path().join("whole.arrow");
    write_arrow(&small, 3000, 100);
    write_arrow(&whole, 3000, 3000);

    let expected = report(&whole);

    assert_eq!(expected["statsScope"]["rows"], 3000);
    assert_eq!(report(&small), expected);
}

#[test]
fn small_orc_stripes_report_the_statistics_of_one_stripe() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.orc");
    let whole = dir.path().join("whole.orc");
    write_orc(&small, 3000, 100);
    write_orc(&whole, 3000, 3000);

    let expected = report(&whole);

    assert_eq!(expected["statsScope"]["rows"], 3000);
    assert_eq!(report(&small), expected);
}

#[test]
fn an_arrow_file_past_the_scan_limit_is_counted_from_its_footer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.arrow");
    write_arrow(&path, 20_000, 1024);

    let info = common::inspect(&path);

    assert_eq!(info.row_count, Some(20_000));
    assert!(info.stats_scope.rows >= 8192, "{:?}", info.stats_scope);
    assert!(!info.stats_scope.complete);
}

#[test]
fn an_orc_file_past_the_scan_limit_scans_at_least_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.orc");
    write_orc(&path, 20_000, 1024);

    let info = common::inspect(&path);

    assert_eq!(info.row_count, Some(20_000));
    assert!(info.stats_scope.rows >= 8192, "{:?}", info.stats_scope);
    assert!(!info.stats_scope.complete);
}
