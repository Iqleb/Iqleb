use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use parquet::basic::Compression;
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use std::sync::Arc;

use crate::common::cut_file::{assert_ends_early, refusals, tag};

fn three_groups() -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(vec![
        (
            "a",
            Arc::new(Int64Array::from_iter_values(0..60)) as ArrayRef,
        ),
        (
            "s",
            Arc::new(StringArray::from_iter_values(
                (0..60).map(|k| format!("row {k}")),
            )),
        ),
    ])
    .unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .set_statistics_enabled(EnabledStatistics::None)
        .set_max_row_group_row_count(Some(20))
        .build();
    parquet_bytes(&batch, Some(properties))
}

#[test]
fn a_parquet_file_cut_at_any_byte_after_its_header_ends_early() {
    let dir = tempfile::tempdir().unwrap();
    let whole = three_groups();
    assert!(whole.len() < 4096, "{}", whole.len());
    let path = dir.path().join("cut.parquet");
    for cut in 4..whole.len() {
        std::fs::write(&path, &whole[..cut]).unwrap();
        assert_ends_early(&path, &format!("cut {cut} of {}", whole.len()));
    }
}

#[test]
fn a_parquet_file_with_its_closing_magic_and_damaged_bytes_inside_is_not_called_cut() {
    let dir = tempfile::tempdir().unwrap();
    let whole = three_groups();
    let path = dir.path().join("damaged.parquet");
    for at in [whole.len() - 12, whole.len() - 40, whole.len() - 100] {
        let mut bytes = whole.clone();
        bytes[at] ^= 0xff;
        std::fs::write(&path, &bytes).unwrap();
        for error in refusals(&path) {
            assert_ne!(tag(&error), "file-ends-early", "byte {at}: {error}");
        }
    }
}

#[test]
fn a_parquet_file_that_does_not_start_with_the_magic_is_not_called_cut() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = three_groups();
    bytes[..4].copy_from_slice(b"XXXX");
    bytes.truncate(bytes.len() - 1);
    let path = dir.path().join("headless.parquet");
    std::fs::write(&path, &bytes).unwrap();
    for error in refusals(&path) {
        assert_ne!(tag(&error), "file-ends-early", "{error}");
    }
}

#[test]
fn a_parquet_file_with_one_damaged_byte_in_its_closing_magic_is_not_called_cut() {
    let dir = tempfile::tempdir().unwrap();
    let whole = three_groups();
    let path = dir.path().join("magic.parquet");
    for back in 1..=4 {
        let mut bytes = whole.clone();
        let at = bytes.len() - back;
        bytes[at] ^= 0x01;
        std::fs::write(&path, &bytes).unwrap();
        for error in refusals(&path) {
            assert_ne!(tag(&error), "file-ends-early", "byte {at}: {error}");
        }
    }
}
