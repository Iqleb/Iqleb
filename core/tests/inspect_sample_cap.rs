use crate::common;
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{ArrayRef, BinaryArray, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use std::sync::Arc;

#[test]
fn sample_cells_of_large_values_are_capped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("blobs.parquet");
    let blob = vec![0u8; 1 << 20];
    let blobs: Vec<Option<&[u8]>> = vec![Some(blob.as_slice()); 3];
    let long_text = "ع".repeat(100_000);
    let texts = vec![Some(long_text.as_str()), Some("short"), None];
    let schema = Arc::new(Schema::new(vec![
        Field::new("blob", DataType::Binary, true),
        Field::new("text", DataType::Utf8, true),
    ]));
    let columns: Vec<ArrayRef> = vec![
        Arc::new(BinaryArray::from(blobs)),
        Arc::new(StringArray::from(texts)),
    ];
    let batch = RecordBatch::try_new(schema, columns).expect("batch");
    std::fs::write(&path, parquet_bytes(&batch, None)).expect("write");

    let info = common::inspect(&path);

    assert_eq!(info.sample.len(), 3);
    for cell in info.sample.iter().flatten().flatten() {
        assert!(cell.chars().count() <= 257, "cell has {} chars", cell.len());
    }
    assert!(info.sample[0][0].as_deref().unwrap().ends_with('…'));
    assert_eq!(info.sample[1][1].as_deref(), Some("short"));
}

#[test]
fn string_extremes_of_large_values_are_capped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let body = format!(
        "id,body
1,{}
2,{}
",
        "x".repeat(1 << 20),
        "y".repeat(1 << 20)
    );
    let path = common::write_file(dir.path(), "huge.csv", body);

    let info = common::inspect(&path);

    let stats = &info.columns[1].stats;
    let min = stats.min.as_deref().unwrap();
    let max = stats.max.as_deref().unwrap();
    assert_eq!(min.chars().count(), 257);
    assert_eq!(max.chars().count(), 257);
    assert!(min.starts_with('x') && min.ends_with('…'));
    assert!(max.starts_with('y') && max.ends_with('…'));
    let json = serde_json::to_string(&info).expect("serialize");
    assert!(json.len() < 8192, "inspection JSON is {} bytes", json.len());
}
