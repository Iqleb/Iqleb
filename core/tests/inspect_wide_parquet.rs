use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};

use crate::common;
use crate::common::parquet_footer::parquet_bytes;

fn write_wide(path: &Path, columns: usize) {
    let schema = Arc::new(Schema::new(
        (0..columns)
            .map(|i| Field::new(format!("c{i}"), DataType::Int64, true))
            .collect::<Vec<_>>(),
    ));
    let arrays: Vec<ArrayRef> = (0..columns)
        .map(|_| Arc::new(Int64Array::from(vec![1])) as ArrayRef)
        .collect();
    let batch = RecordBatch::try_new(schema, arrays).expect("batch");
    std::fs::write(path, parquet_bytes(&batch, None)).expect("write");
}

fn fastest_inspect(path: &Path) -> Duration {
    (0..3)
        .map(|_| {
            let start = Instant::now();
            let info = common::inspect(path);
            let elapsed = start.elapsed();
            assert!(!info.columns.is_empty());
            elapsed
        })
        .min()
        .expect("three runs")
}

#[test]
fn inspect_time_grows_linearly_with_column_count() {
    let dir = tempfile::tempdir().expect("tempdir");
    let small = dir.path().join("small.parquet");
    let large = dir.path().join("large.parquet");
    write_wide(&small, 2000);
    write_wide(&large, 8000);

    let small_time = fastest_inspect(&small);
    let large_time = fastest_inspect(&large);

    assert!(
        large_time < small_time * 9,
        "4x the columns took {large_time:?} against {small_time:?}"
    );
}
