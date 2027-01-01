use crate::common;
use crate::common::rich::base64;
use crate::damaged_data_pages::{convert_error, mutants, parquet_bytes};

use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use arrow::ipc::writer::{DictionaryTracker, IpcDataGenerator, IpcWriteContext, IpcWriteOptions};
use iqleb_core::IqlebError;
use parquet::arrow::arrow_writer::ArrowWriterOptions;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use std::path::PathBuf;
use std::sync::Arc;

const BANNED: [&str; 9] = [
    "Parquet error",
    "Arrow:",
    "EOF:",
    "External:",
    "ErrorTrace",
    "Required field",
    "Unexpected",
    "ARROW:schema",
    "Invalid symbol",
];

const CLASSES: [(&str, &[&str]); 3] = [
    (
        "the footer is damaged",
        &["parquet-footer-damaged", "parquet-footer-overruns"],
    ),
    (
        "the embedded Arrow schema is damaged",
        &["parquet-arrow-schema-damaged"],
    ),
    (
        "the file is shorter than its footer says",
        &["parquet-file-ends-before-footer"],
    ),
];

fn damaged_tail(bytes: &[u8]) -> std::ops::Range<usize> {
    let tail = bytes.len() - 8;
    let footer = u32::from_le_bytes(bytes[tail..tail + 4].try_into().unwrap()) as usize;
    tail - footer..bytes.len()
}

fn assert_plain_footer_wording(found: &[(PathBuf, IqlebError)]) -> [usize; 3] {
    let mut reached = [0; 3];
    for (path, error) in found {
        let message = error.to_string();
        for banned in BANNED {
            assert!(!message.contains(banned), "{banned}: {message}");
        }
        for (index, (wording, tags)) in CLASSES.iter().enumerate() {
            if !message.ends_with(&format!("expected Parquet: {wording}")) {
                continue;
            }
            reached[index] += 1;
            assert_eq!(error.kind(), "invalid-data", "{error}");
            assert!(message.contains(" isn't valid — "), "{error}");
            assert!(
                error
                    .fields()
                    .iter()
                    .any(|(key, value)| *key == "detailTag" && tags.contains(&value.as_str())),
                "{error}"
            );
            let inspected = iqleb_core::inspect(path, None).unwrap_err();
            assert_eq!(inspected.to_string(), message);
        }
    }
    reached
}

#[test]
fn a_damaged_parquet_footer_or_embedded_arrow_schema_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    for compression in [
        Compression::SNAPPY,
        Compression::UNCOMPRESSED,
        Compression::GZIP(Default::default()),
        Compression::ZSTD(Default::default()),
    ] {
        let bytes = parquet_bytes(compression);
        let found = mutants(
            dir.path(),
            "bad.parquet",
            &bytes,
            damaged_tail(&bytes),
            0x40,
        );
        let reached = assert_plain_footer_wording(&found);
        assert!(reached[0] > 0 && reached[1] > 0, "{reached:?}");
    }
}

#[test]
fn a_parquet_file_cut_short_of_its_footer_length_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = parquet_bytes(Compression::SNAPPY);
    let length = bytes.len() - 8;
    bytes[length..length + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let path = common::write_file(dir.path(), "short.parquet", bytes);
    let error = convert_error(&path).unwrap();
    assert!(
        error
            .to_string()
            .ends_with("expected Parquet: the file is shorter than its footer says"),
        "{error}"
    );
    let inspected = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(inspected.to_string(), error.to_string());
}

fn assert_embedded_schema_refusal(path: &std::path::Path) {
    let error = convert_error(path).unwrap();
    assert!(
        error
            .to_string()
            .ends_with("expected Parquet: the embedded Arrow schema is damaged"),
        "{error}"
    );
    let inspected = iqleb_core::inspect(path, None).unwrap_err();
    assert_eq!(inspected.to_string(), error.to_string());
}

#[test]
fn a_footer_field_name_that_disagrees_with_the_embedded_arrow_schema_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = parquet_bytes(Compression::SNAPPY);
    let footer = damaged_tail(&bytes);
    let at = footer.start
        + bytes[footer]
            .windows(4)
            .position(|window| window == b"name")
            .unwrap();
    bytes[at] ^= 0x40;
    assert_embedded_schema_refusal(&common::write_file(dir.path(), "name.parquet", bytes));
}

#[test]
fn an_embedded_arrow_schema_that_is_another_ipc_message_is_refused_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let column: ArrayRef = Arc::new(Int64Array::from_iter_values(0..4));
    let batch = RecordBatch::try_from_iter([("id", column)]).unwrap();
    let message = IpcDataGenerator::default()
        .encode(
            &batch,
            &mut DictionaryTracker::new(false),
            &IpcWriteOptions::default(),
            &mut IpcWriteContext::default(),
        )
        .unwrap()
        .1
        .ipc_message;
    let properties = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new(
            "ARROW:schema".to_string(),
            base64(&message),
        )]))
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
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    assert_embedded_schema_refusal(&common::write_file(dir.path(), "message.parquet", bytes));
}
