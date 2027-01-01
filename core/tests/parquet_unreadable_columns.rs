use crate::common;
use crate::common::error_fields::field;
use crate::common::parquet_footer::parquet_bytes;
use crate::common::rich::base64;
use crate::parquet_unsupported_features::assert_same_refusal;

use arrow::array::{
    ArrayRef, FixedSizeBinaryArray, Int32Array, Int64Array, RecordBatch, StructArray,
};
use arrow::datatypes::{DataType, Field, Fields, Schema};
use arrow::ipc::writer::{DictionaryTracker, IpcDataGenerator, IpcWriteOptions};
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_writer::ArrowWriterOptions;
use parquet::arrow::ArrowWriter;
use parquet::basic::{BrotliLevel, Compression, GzipLevel, ZstdLevel};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::path::Path;
use std::sync::Arc;

const READABLE: &str = "uncompressed, snappy, gzip, brotli, lz4, lz4_raw and zstd";

fn wide_column(rows: usize) -> FixedSizeBinaryArray {
    FixedSizeBinaryArray::try_from_iter((0..rows).map(|i| [i as u8; 16])).unwrap()
}

fn hint(schema: &Schema, bits: Option<u8>) -> String {
    let mut message = IpcDataGenerator::default()
        .schema_to_bytes_with_dictionary_tracker(
            schema,
            &mut DictionaryTracker::new(true),
            &IpcWriteOptions::default(),
        )
        .ipc_message;
    if let Some(bits) = bits {
        let at: Vec<usize> = message
            .windows(4)
            .enumerate()
            .filter(|(_, window)| *window == [64, 0, 0, 0])
            .map(|(at, _)| at)
            .collect();
        assert_eq!(at.len(), 1, "one 64-bit integer in the hint");
        message[at[0]] = bits;
    }
    let mut framed = vec![255u8; 4];
    framed.extend((message.len() as u32).to_le_bytes());
    framed.extend(message);
    base64(&framed)
}

fn write_with_hint(
    dir: &Path,
    name: &str,
    batch: &RecordBatch,
    hint: String,
) -> std::path::PathBuf {
    let properties = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new("ARROW:schema".to_string(), hint)]))
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new_with_options(
        &mut bytes,
        batch.schema(),
        ArrowWriterOptions::new()
            .with_properties(properties)
            .with_skip_arrow_metadata(true),
    )
    .unwrap();
    writer.write(batch).unwrap();
    writer.close().unwrap();
    common::write_file(dir, name, bytes)
}

fn flat_file(dir: &Path, bits: Option<u8>) -> std::path::PathBuf {
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("a", Arc::new(Int32Array::from_iter_values(0..3))),
        ("b", Arc::new(wide_column(3))),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let recorded = Schema::new(vec![
        Field::new("a", DataType::Int32, false),
        Field::new("b", DataType::Int64, false),
    ]);
    write_with_hint(dir, "wide.parquet", &batch, hint(&recorded, bits))
}

fn nested_file(dir: &Path) -> std::path::PathBuf {
    let inner = Field::new("x", DataType::FixedSizeBinary(16), false);
    let column = StructArray::new(
        Fields::from(vec![inner]),
        vec![Arc::new(wide_column(3)) as ArrayRef],
        None,
    );
    let batch = RecordBatch::try_from_iter([("s", Arc::new(column) as ArrayRef)]).unwrap();
    let recorded = Schema::new(vec![Field::new(
        "s",
        DataType::Struct(Fields::from(vec![Field::new("x", DataType::Int64, false)])),
        false,
    )]);
    write_with_hint(dir, "nested.parquet", &batch, hint(&recorded, Some(128)))
}

fn plain_file(dir: &Path, compression: Compression) -> std::path::PathBuf {
    let column: ArrayRef = Arc::new(Int64Array::from_iter_values(1..4));
    let batch = RecordBatch::try_from_iter([("a", column)]).unwrap();
    let properties = WriterProperties::builder()
        .set_compression(compression)
        .build();
    common::write_file(
        dir,
        "plain.parquet",
        parquet_bytes(&batch, Some(properties)),
    )
}

fn lzo_file(dir: &Path) -> std::path::PathBuf {
    let mut bytes = std::fs::read(plain_file(dir, Compression::UNCOMPRESSED)).unwrap();
    let needle = b"\x19\x18\x01a\x15\x00";
    let at: Vec<usize> = bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(_, window)| *window == needle)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(at.len(), 1, "one codec field in the footer");
    bytes[at[0] + needle.len() - 1] = 0x06;
    common::write_file(dir, "lzo.parquet", bytes)
}

#[test]
fn a_128_bit_integer_hint_is_refused_naming_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let error = assert_same_refusal(&flat_file(dir.path(), Some(128)));
    assert_eq!(error.kind(), "read-failed");
    assert_eq!(
        error.to_string(),
        format!(
            "Failed while reading '{}': column 'b' is a 128-bit integer, which Iqleb can't read. Cast it to Int64 or Decimal in the program that wrote the file.",
            dir.path().join("wide.parquet").display()
        )
    );
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-wide-integer".to_string())
    );
    assert_eq!(field(&error, "column"), Some("b".to_string()));
    assert_eq!(field(&error, "bits"), Some("128".to_string()));
    assert!(!error.to_string().contains("corrupt"));
}

#[test]
fn a_128_bit_integer_inside_a_struct_is_named_by_its_dotted_path() {
    let dir = tempfile::tempdir().unwrap();
    let error = assert_same_refusal(&nested_file(dir.path()));
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-wide-integer".to_string())
    );
    assert_eq!(field(&error, "column"), Some("s.x".to_string()));
}

#[test]
fn a_hint_that_panics_for_another_reason_keeps_its_wording() {
    let dir = tempfile::tempdir().unwrap();
    let error = assert_same_refusal(&flat_file(dir.path(), Some(24)));
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-panicked".to_string())
    );
    assert!(error.to_string().contains("corrupt Parquet file"));
}

#[test]
fn a_64_bit_hint_converts() {
    let dir = tempfile::tempdir().unwrap();
    let column: ArrayRef = Arc::new(Int64Array::from_iter_values(1..4));
    let batch = RecordBatch::try_from_iter([("b", column)]).unwrap();
    let recorded = Schema::new(vec![Field::new("b", DataType::Int64, false)]);
    let path = write_with_hint(dir.path(), "ok.parquet", &batch, hint(&recorded, None));
    let output = common::convert_to(&path, OutputFormat::Csv);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "b\n1\n2\n3\n");
}

#[test]
fn an_lzo_column_is_refused_naming_the_codec_and_the_readable_ones() {
    let dir = tempfile::tempdir().unwrap();
    let error = assert_same_refusal(&lzo_file(dir.path()));
    assert_eq!(error.kind(), "read-failed");
    assert_eq!(
        error.to_string(),
        format!(
            "Failed while reading '{}': the file uses the Parquet codec LZO, which Iqleb can't read. It reads {READABLE}; re-save the file with one of them.",
            dir.path().join("lzo.parquet").display()
        )
    );
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-codec-unsupported".to_string())
    );
    assert_eq!(field(&error, "codec"), Some("LZO".to_string()));
    for banned in ["NYI", "Parquet argument error", "not supported yet"] {
        assert!(!error.to_string().contains(banned), "{banned}");
    }
}

#[test]
fn every_codec_the_refusal_lists_converts() {
    let dir = tempfile::tempdir().unwrap();
    let listed = [
        Compression::UNCOMPRESSED,
        Compression::SNAPPY,
        Compression::GZIP(GzipLevel::default()),
        Compression::BROTLI(BrotliLevel::default()),
        Compression::LZ4,
        Compression::LZ4_RAW,
        Compression::ZSTD(ZstdLevel::default()),
    ];
    assert_eq!(
        READABLE.replace(" and ", ", ").split(", ").count(),
        listed.len()
    );
    for compression in listed {
        let output = common::convert_to(&plain_file(dir.path(), compression), OutputFormat::Csv);
        assert_eq!(std::fs::read_to_string(output).unwrap(), "a\n1\n2\n3\n");
    }
}

#[test]
fn a_64_bit_column_beside_a_hint_that_panics_is_not_blamed() {
    let dir = tempfile::tempdir().unwrap();
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("a", Arc::new(Int64Array::from_iter_values(0..3))),
        ("b", Arc::new(Int32Array::from_iter_values(0..3))),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let mut message = IpcDataGenerator::default()
        .schema_to_bytes_with_dictionary_tracker(
            &batch.schema(),
            &mut DictionaryTracker::new(true),
            &IpcWriteOptions::default(),
        )
        .ipc_message;
    let at = message
        .windows(4)
        .position(|window| window == [32, 0, 0, 0])
        .unwrap();
    message[at] = 24;
    let mut framed = vec![255u8; 4];
    framed.extend((message.len() as u32).to_le_bytes());
    framed.extend(message);
    let path = write_with_hint(dir.path(), "beside.parquet", &batch, base64(&framed));
    let error = assert_same_refusal(&path);
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-panicked".to_string())
    );
}

#[test]
fn a_footer_refused_for_another_reason_is_not_blamed_on_a_wide_integer_hint() {
    let dir = tempfile::tempdir().unwrap();
    let recorded = Schema::new(vec![Field::new("a", DataType::Int64, false)]);
    let properties = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new(
            "ARROW:schema".to_string(),
            hint(&recorded, Some(128)),
        )]))
        .build();
    let schema =
        parse_message_type("message m { repeated group l (LIST) { repeated int32 array; } }")
            .unwrap();
    let mut bytes = Vec::new();
    SerializedFileWriter::new(&mut bytes, Arc::new(schema), Arc::new(properties))
        .unwrap()
        .close()
        .unwrap();
    let path = common::write_file(dir.path(), "outside.parquet", bytes);
    let error = assert_same_refusal(&path);
    assert_eq!(error.kind(), "unsupported-parquet-column");
}

#[test]
fn an_integer_hint_one_bit_wider_than_64_is_already_a_wide_integer() {
    let dir = tempfile::tempdir().unwrap();
    let error = assert_same_refusal(&flat_file(dir.path(), Some(65)));
    assert_eq!(field(&error, "bits"), Some("65".to_string()));
}
