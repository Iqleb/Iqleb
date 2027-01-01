use arrow::array::{ArrayRef, Float64Array, RecordBatch};
use arrow::ipc::writer::{FileWriter, IpcWriteOptions};
use arrow::ipc::MetadataVersion;
use iqleb_core::{inspect, OutputFormat};
use std::sync::Arc;

use crate::arrow_ipc_footer::sweep;
use crate::common::convert_to;

fn legacy_file(rows: usize) -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(vec![(
        "f",
        Arc::new(Float64Array::from_iter_values(
            (0..rows).map(|i| i as f64 / 3.0),
        )) as ArrayRef,
    )])
    .unwrap();
    let options = IpcWriteOptions::try_new(8, true, MetadataVersion::V4).unwrap();
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new_with_options(&mut out, &batch.schema(), options).unwrap();
    if rows > 0 {
        writer.write(&batch).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out
}

#[test]
fn a_legacy_file_without_batches_converts_to_a_header_only_csv() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("x.arrow");
    std::fs::write(&input, legacy_file(0)).unwrap();
    let output = convert_to(&input, OutputFormat::Csv);
    assert_eq!(std::fs::read_to_string(&output).unwrap().trim_end(), "f");
    assert_eq!(inspect(&input, None).unwrap().row_count, Some(0));
}

#[test]
fn a_legacy_file_with_a_batch_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("x.arrow");
    std::fs::write(&input, legacy_file(5)).unwrap();
    let output = convert_to(&input, OutputFormat::Csv);
    assert_eq!(std::fs::read_to_string(&output).unwrap().lines().count(), 6);
}

#[test]
fn no_footer_byte_changes_the_data_of_a_legacy_file() {
    for rows in [0, 5] {
        let (refused, identical) = sweep("legacy", &legacy_file(rows));
        assert!(
            refused > 0 && identical > 0,
            "{rows}: {refused} {identical}"
        );
    }
}

#[test]
fn an_unreadable_legacy_first_message_leaves_the_footer_in_charge() {
    let data = legacy_file(0);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("x.arrow");
    let start = data[6..].iter().position(|&b| b != 0).unwrap() + 6;
    let length = u32::from_le_bytes(data[start..start + 4].try_into().unwrap());
    for declared in [length + 4, length + 8, 0, 0x00ff_ffff, 0x7fff_ffff] {
        let mut damaged = data.clone();
        damaged[start..start + 4].copy_from_slice(&declared.to_le_bytes());
        std::fs::write(&input, &damaged).unwrap();
        let output = convert_to(&input, OutputFormat::Csv);
        assert_eq!(
            std::fs::read_to_string(&output).unwrap().trim_end(),
            "f",
            "{declared}"
        );
    }
}
