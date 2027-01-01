use arrow::array::{ArrayRef, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use std::path::PathBuf;
use std::sync::Arc;

use super::padded::{text_column, text_column_steps};

fn marker(column: usize) -> Vec<u8> {
    format!("mk{column:06}").into_bytes()
}

fn damaged_file(columns: usize, bad: usize) -> (tempfile::TempDir, PathBuf) {
    let schema = Arc::new(Schema::new(
        (0..columns)
            .map(|c| Field::new(format!("c{c}"), DataType::Utf8, false))
            .collect::<Vec<_>>(),
    ));
    let arrays: Vec<ArrayRef> = (0..columns)
        .map(|c| {
            let value = String::from_utf8(marker(c)).unwrap();
            Arc::new(StringArray::from_iter_values([value])) as ArrayRef
        })
        .collect();
    let mut bytes = Vec::new();
    let mut writer = FileWriter::try_new(&mut bytes, &schema).unwrap();
    writer
        .write(&RecordBatch::try_new(schema.clone(), arrays).unwrap())
        .unwrap();
    writer.finish().unwrap();
    drop(writer);
    let target = marker(bad);
    let at = bytes
        .windows(target.len())
        .position(|window| window == target.as_slice())
        .unwrap();
    bytes[at..at + target.len()].fill(0xff);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("damaged.arrow");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn the_damaged_text_column_is_located_wherever_it_sits() {
    for bad in [0, 1, 7, 12, 19] {
        let (_dir, path) = damaged_file(20, bad);
        let located = text_column(&path, Some(0)).unwrap().to_string();
        assert!(located.contains(&format!("c{bad}")), "{bad}: {located}");
    }
}

#[test]
fn an_undamaged_batch_locates_no_text_column() {
    let (_dir, path) = damaged_file(6, 3);
    assert!(text_column(&path, Some(1)).is_none());
}

#[test]
fn text_column_steps_stay_near_linear_with_the_column_count() {
    let (_small, at_n) = damaged_file(300, 299);
    let (_large, at_8n) = damaged_file(2400, 2399);
    let at_n = text_column_steps(&at_n, Some(0));
    let at_8n = text_column_steps(&at_8n, Some(0));
    assert!(at_8n <= 12 * at_n, "{at_n} then {at_8n}");
}
