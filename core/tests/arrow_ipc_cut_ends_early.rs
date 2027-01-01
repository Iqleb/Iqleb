use arrow::array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use arrow::ipc::writer::FileWriter;
use std::sync::Arc;

use crate::common::cut_file::{assert_ends_early, refusals, tag};

fn arrow_bytes() -> Vec<u8> {
    let batch = |first: i64| {
        RecordBatch::try_from_iter(vec![
            (
                "a",
                Arc::new(Int64Array::from_iter_values(first..first + 20)) as ArrayRef,
            ),
            (
                "s",
                Arc::new(StringArray::from_iter_values(
                    (first..first + 20).map(|k| format!("row {k}")),
                )),
            ),
        ])
        .unwrap()
    };
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &batch(0).schema()).unwrap();
    for first in [0, 20, 40] {
        writer.write(&batch(first)).unwrap();
    }
    writer.finish().unwrap();
    out
}

#[test]
fn an_arrow_ipc_file_cut_at_any_byte_after_its_header_ends_early() {
    let dir = tempfile::tempdir().unwrap();
    let whole = arrow_bytes();
    assert!(whole.len() < 4096, "{}", whole.len());
    let path = dir.path().join("cut.arrow");
    for cut in 6..whole.len() {
        std::fs::write(&path, &whole[..cut]).unwrap();
        assert_ends_early(&path, &format!("cut {cut} of {}", whole.len()));
    }
}

#[test]
fn an_arrow_ipc_file_with_its_closing_magic_and_damaged_bytes_inside_is_not_called_cut() {
    let dir = tempfile::tempdir().unwrap();
    let whole = arrow_bytes();
    let path = dir.path().join("damaged.arrow");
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
fn an_arrow_ipc_file_with_one_damaged_byte_in_its_closing_magic_is_not_called_cut() {
    let dir = tempfile::tempdir().unwrap();
    let whole = arrow_bytes();
    let path = dir.path().join("magic.arrow");
    for back in 1..=6 {
        let mut bytes = whole.clone();
        let at = bytes.len() - back;
        bytes[at] ^= 0x01;
        std::fs::write(&path, &bytes).unwrap();
        for error in refusals(&path) {
            assert_ne!(tag(&error), "file-ends-early", "byte {at}: {error}");
        }
    }
}
