use super::support::*;
use crate::common;
use arrow::array::{Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use common::{convert_to, write_file};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::sync::Arc;

fn int_batch(rows: i64) -> RecordBatch {
    RecordBatch::try_from_iter(vec![(
        "id",
        Arc::new(Int64Array::from_iter_values(0..rows)) as arrow::array::ArrayRef,
    )])
    .unwrap()
}

fn with_body_length(mut data: Vec<u8>, body_length: i64) -> Vec<u8> {
    let range = footer_range(&data);
    let footer = arrow::ipc::root_as_footer(&data[range.clone()]).unwrap();
    let at = footer.recordBatches().unwrap().bytes().as_ptr() as usize - data.as_ptr() as usize;
    data[at + 16..at + 24].copy_from_slice(&body_length.to_le_bytes());
    data
}

fn with_compressed_length(mut data: Vec<u8>, magic: &[u8], length: i64) -> Vec<u8> {
    let at = data.windows(magic.len()).position(|w| w == magic).unwrap();
    data[at - 8..at].copy_from_slice(&length.to_le_bytes());
    data
}

fn with_invalid_time_unit() -> Vec<u8> {
    let schema_of_unit = |unit| {
        let schema = Schema::new(vec![Field::new("t", DataType::Timestamp(unit, None), true)]);
        let batch = RecordBatch::new_empty(Arc::new(schema));
        ipc_bytes(&batch, Default::default())
    };
    let milli = schema_of_unit(arrow::datatypes::TimeUnit::Millisecond);
    let micro = schema_of_unit(arrow::datatypes::TimeUnit::Microsecond);
    let mut data = milli.clone();
    let last = (0..milli.len())
        .rev()
        .find(|&i| milli[i] != micro[i])
        .unwrap();
    data[last] = 0x7f;
    data
}

fn null_rows_batch(rows: usize) -> RecordBatch {
    RecordBatch::try_from_iter(vec![(
        "n",
        Arc::new(arrow::array::NullArray::new(rows)) as arrow::array::ArrayRef,
    )])
    .unwrap()
}

fn crafted_files() -> Vec<(&'static str, Vec<u8>)> {
    use arrow::ipc::writer::IpcWriteOptions;
    use arrow::ipc::CompressionType;
    let compressed = |codec| {
        ipc_bytes(
            &int_batch(100),
            IpcWriteOptions::default()
                .try_with_compression(Some(codec))
                .unwrap(),
        )
    };
    let plain = ipc_bytes(&int_batch(2), Default::default());
    vec![
        ("huge_body.arrow", with_body_length(plain.clone(), 1 << 40)),
        ("negative_body.arrow", with_body_length(plain.clone(), -1)),
        ("max_body.arrow", with_body_length(plain, i64::MAX)),
        (
            "lz4_bomb.arrow",
            with_compressed_length(
                compressed(CompressionType::LZ4_FRAME),
                &[0x04, 0x22, 0x4d, 0x18],
                1 << 45,
            ),
        ),
        (
            "zstd_bomb.arrow",
            with_compressed_length(
                compressed(CompressionType::ZSTD),
                &[0x28, 0xb5, 0x2f, 0xfd],
                1 << 45,
            ),
        ),
        (
            "null_rows.arrow",
            ipc_bytes(&null_rows_batch(1 << 31), Default::default()),
        ),
        ("bad_enum.arrow", with_invalid_time_unit()),
    ]
}

fn assert_refused_without_leftovers(name: &str, data: &[u8], kind: &str) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, data);
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let converted = convert(&input, &output, &options, |_| {}).expect_err(name);
    let inspected = iqleb_core::inspect(&input, None).expect_err(name);
    for err in [converted, inspected] {
        assert_eq!(err.kind(), kind, "{name}: {err}");
        let message = err.to_string();
        if kind == "invalid-data" {
            assert!(message.contains("Arrow IPC (Feather)"), "{name}: {message}");
        }
        assert!(message.contains(name), "{name}: {message}");
        assert!(!message.contains("os error"), "{name}: {message}");
    }
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|file| file != name)
        .collect();
    assert!(leftovers.is_empty(), "{name}: {leftovers:?}");
}

#[test]
fn crafted_headers_are_refused_as_invalid_data_without_aborting() {
    for (name, data) in crafted_files() {
        assert!(data.len() < 2048, "{name} is {} bytes", data.len());
        let kind = if name.ends_with("_bomb.arrow") {
            "needs-memory"
        } else {
            "invalid-data"
        };
        assert_refused_without_leftovers(name, &data, kind);
    }
}

#[test]
fn an_empty_arrow_file_is_refused_as_empty_input() {
    for name in ["empty.arrow", "empty.feather"] {
        assert_refused_without_leftovers(name, &[], "empty-input");
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), name, [0u8; 0]);
        let message = iqleb_core::inspect(&input, None).unwrap_err().to_string();
        assert!(message.contains("contains no data to convert"), "{message}");
    }
}

#[test]
fn every_truncation_of_an_arrow_file_is_refused_without_an_os_error() {
    let data = ipc_bytes(&int_batch(3), Default::default());
    for len in 1..data.len() {
        assert_refused_without_leftovers("cut.arrow", &data[..len], "invalid-data");
    }
}

#[test]
fn a_valid_arrow_file_still_converts_after_the_preflight() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "ok.arrow",
        ipc_bytes(&int_batch(100), Default::default()),
    );
    let output = convert_to(&input, OutputFormat::Csv);
    assert_eq!(
        std::fs::read_to_string(output).unwrap().lines().count(),
        101
    );
}
