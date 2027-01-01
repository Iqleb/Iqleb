use crate::common::parquet_footer::parquet_bytes;
use crate::common::{convert_to, inspect};
use arrow::array::{Array, Decimal32Array, Decimal64Array, RecordBatch};
use iqleb_core::OutputFormat;
use std::path::Path;
use std::sync::Arc;

fn narrow_parquet(path: &Path) {
    let columns: Vec<(&str, Arc<dyn Array>)> = vec![
        (
            "d32",
            Arc::new(
                Decimal32Array::from(vec![Some(150), None, Some(-999)])
                    .with_precision_and_scale(5, 2)
                    .unwrap(),
            ),
        ),
        (
            "d64",
            Arc::new(
                Decimal64Array::from(vec![Some(123_456_789), Some(1), None])
                    .with_precision_and_scale(12, 2)
                    .unwrap(),
            ),
        ),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    std::fs::write(path, parquet_bytes(&batch, None)).unwrap();
}

#[test]
fn a_parquet_file_with_decimal32_and_decimal64_columns_converts_to_exact_text() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("narrow.parquet");
    narrow_parquet(&source);
    let text = std::fs::read_to_string(convert_to(&source, OutputFormat::Csv)).unwrap();
    assert_eq!(text, "d32,d64\n1.50,1234567.89\n,0.01\n-9.99,\n");
}

#[test]
fn inspect_reports_the_exact_extremes_of_parquet_narrow_decimals() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("narrow.parquet");
    narrow_parquet(&source);
    let columns = inspect(&source).columns;
    assert_eq!(columns[0].stats.min.as_deref(), Some("-9.99"));
    assert_eq!(columns[0].stats.max.as_deref(), Some("1.50"));
    assert_eq!(columns[1].stats.min.as_deref(), Some("0.01"));
    assert_eq!(columns[1].stats.max.as_deref(), Some("1234567.89"));
}
