use crate::common;
use crate::common::ipc_file::ipc_bytes;
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use arrow::ipc::writer::IpcWriteOptions;
use arrow::ipc::CompressionType;
use common::write_file;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::sync::Arc;

fn column_bytes(options: IpcWriteOptions) -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(vec![(
        "a",
        Arc::new(Int64Array::from(vec![
            Some(1),
            None,
            Some(3),
            Some(4),
            Some(5),
        ])) as ArrayRef,
    )])
    .unwrap();
    ipc_bytes(&batch, options)
}

fn with_null_count(count: i64) -> Vec<u8> {
    with_null_count_in(column_bytes(IpcWriteOptions::default()), count)
}

fn with_null_count_in(mut bytes: Vec<u8>, count: i64) -> Vec<u8> {
    let node: Vec<u8> = [5i64, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
    let at = bytes.windows(16).position(|w| w == node).unwrap();
    bytes[at + 8..at + 16].copy_from_slice(&count.to_le_bytes());
    bytes
}

fn refusal(count: i64) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "damaged.arrow", with_null_count(count));
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let error = convert(&path, &dir.path().join("out.jsonl"), &options, |_| {})
        .expect_err("a damaged null count must be refused");
    assert!(inspect(&path, None).is_err());
    assert!(!dir.path().join("out.jsonl").exists());
    error
}

#[test]
fn a_negative_null_count_is_refused_as_damaged() {
    for count in [
        -1,
        i64::MIN,
        i64::from_le_bytes([0, 0, 0, 0, 0, 0, 0, 237]),
        i64::from_le_bytes([1, 0, 0, 0, 0, 0, 0, 237]),
    ] {
        let error = refusal(count);
        assert_eq!(error.kind(), "invalid-data", "{count}");
        assert!(
            format!("{:?}", error.fields()).contains("arrow-ipc-damaged"),
            "{count}: {error}"
        );
        assert!(
            error
                .to_string()
                .contains("the data of a column in the Arrow IPC file is inconsistent"),
            "{count}: {error}"
        );
    }
}

#[test]
fn a_null_count_beyond_the_length_or_off_the_bitmap_is_refused() {
    for count in [2, 5, 6, i64::MAX] {
        assert_eq!(refusal(count).kind(), "invalid-data", "{count}");
    }
}

#[test]
fn a_zero_null_count_reads_as_no_nulls_like_pyarrow() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "zero.arrow", with_null_count(0));
    let output = common::convert_to(&path, OutputFormat::Jsonl);
    assert_eq!(std::fs::read_to_string(output).unwrap().lines().count(), 5);
}

#[test]
fn a_negative_null_count_in_one_of_several_columns_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "pyarrow.arrow",
        include_bytes!("../fixtures/arrow-node-null-count/negative_count_in_second_column.arrow"),
    );
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let error = convert(&path, &dir.path().join("out.jsonl"), &options, |_| {})
        .expect_err("a damaged null count must be refused");
    assert_eq!(error.kind(), "invalid-data");
}

#[test]
fn a_bad_null_count_in_a_compressed_batch_is_refused() {
    for codec in [CompressionType::LZ4_FRAME, CompressionType::ZSTD] {
        for count in [-1, 6] {
            let options = IpcWriteOptions::default()
                .try_with_compression(Some(codec))
                .unwrap();
            let dir = tempfile::tempdir().unwrap();
            let path = write_file(
                dir.path(),
                "compressed.arrow",
                with_null_count_in(column_bytes(options), count),
            );
            let options = ConvertOptions {
                to: OutputFormat::Jsonl,
                ..Default::default()
            };
            let error = convert(&path, &dir.path().join("out.jsonl"), &options, |_| {})
                .expect_err("a damaged null count must be refused");
            assert_eq!(error.kind(), "invalid-data", "{codec:?} {count}");
            assert!(
                error
                    .to_string()
                    .contains("the data of a column in the Arrow IPC file is inconsistent"),
                "{codec:?} {count}: {error}"
            );
        }
    }
}
