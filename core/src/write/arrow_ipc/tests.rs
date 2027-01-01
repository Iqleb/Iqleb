use super::*;
use arrow::datatypes::{DataType, Field, Schema};
use std::sync::Arc;

#[test]
fn a_destination_that_cannot_be_created_is_a_write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("out.arrow");
    let source = BatchSource {
        schema: Arc::new(Schema::new(vec![Field::new("id", DataType::Int32, false)])),
        total_rows: None,
        bytes_read: None,
        batches: Box::new(std::iter::empty()),
        note: None,
        metadata_stats: None,
    };
    let mut progress = ProgressThrottle::new(|_: Progress| {}, None, 0, None);
    let error = write(
        source,
        Destination {
            path: &path,
            display: &path,
        },
        &mut progress,
    )
    .unwrap_err();

    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(!error.to_string().contains("Could not read"), "{error}");
}
