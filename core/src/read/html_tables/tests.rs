use std::path::Path;

use super::{memory_refusal, open};
use crate::cancel::ConversionCancellation;
use crate::read::BATCH_SIZE;
use crate::IqlebError;

#[test]
fn a_file_that_needs_the_whole_share_is_read_and_one_byte_less_refuses_it() {
    let path = Path::new("a.html");
    assert!(memory_refusal(path, 10, 160).is_none());
    assert!(memory_refusal(path, 10, 159).is_some());
}

#[test]
fn a_length_beyond_the_largest_count_is_refused_with_its_size() {
    let error = memory_refusal(Path::new("a.html"), 1 << 60, 1 << 20).expect("over the share");
    assert!(error.to_string().contains("(16384.0 PiB)"), "{error}");
}

#[test]
fn rows_past_one_batch_go_to_the_next_and_the_columns_accept_nulls() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.html");
    let rows = "<tr><td>x</td></tr>".repeat(BATCH_SIZE + 1);
    std::fs::write(&path, format!("<table>{rows}</table>")).unwrap();
    let source = open(&path, None, &ConversionCancellation::new()).unwrap();
    assert!(source.schema.field(0).is_nullable());
    let sizes: Vec<usize> = source
        .batches
        .map(|batch| batch.unwrap().num_rows())
        .collect();
    assert_eq!(sizes, [BATCH_SIZE, 1]);
}

#[test]
fn a_cancelled_read_is_reported_as_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.html");
    std::fs::write(&path, "<table><tr><td>x</td></tr></table>").unwrap();
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    assert!(matches!(
        open(&path, None, &cancellation),
        Err(IqlebError::Cancelled { .. })
    ));
}
