use crate::common;
use crate::common::error_fields::{convert_error, field};
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use iqleb_core::{IqlebError, OutputFormat};
use parquet::file::properties::WriterProperties;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const DAMAGED: &str = "isn't valid — expected Parquet: the footer is damaged";

fn plain_bytes() -> Vec<u8> {
    let column: ArrayRef = Arc::new(Int64Array::from_iter_values(1..4));
    let batch = RecordBatch::try_from_iter([("a", column)]).unwrap();
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn with_encoding(dir: &Path, id: u8) -> PathBuf {
    let mut bytes = plain_bytes();
    let needle = b"\x19\x25\x00\x06";
    let at: Vec<usize> = bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(_, window)| *window == needle)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(at.len(), 1, "one encodings list in the footer");
    bytes[at[0] + 2] = id << 1;
    common::write_file(dir, "encoding.parquet", bytes)
}

fn flba_timestamp_footer() -> Vec<u8> {
    let mut footer = vec![0x15, 0x02, 0x19, 0x2c];
    footer.extend([0x48, 0x01, b'm', 0x15, 0x02, 0x00]);
    footer.extend([0x15, 0x0e, 0x15, 0x18, 0x15, 0x02, 0x18, 0x05]);
    footer.extend(b"stamp");
    footer.extend([0x6c, 0x8c, 0x11, 0x1c, 0x1c, 0x00, 0x00, 0x00, 0x00, 0x00]);
    footer.extend([0x16, 0x00, 0x19, 0x0c, 0x00]);
    footer
}

fn framed(footer: &[u8]) -> Vec<u8> {
    let mut bytes = b"PAR1".to_vec();
    bytes.extend(footer);
    bytes.extend((footer.len() as u32).to_le_bytes());
    bytes.extend(b"PAR1");
    bytes
}

pub(crate) fn assert_same_refusal(path: &Path) -> IqlebError {
    let error = convert_error(path);
    let inspected = iqleb_core::inspect(path, None).unwrap_err();
    assert_eq!(inspected.to_string(), error.to_string());
    assert_eq!(field(&inspected, "detailTag"), field(&error, "detailTag"));
    error
}

#[test]
fn an_alp_encoded_column_is_refused_naming_the_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = with_encoding(dir.path(), 10);
    let error = assert_same_refusal(&path);
    assert_eq!(error.kind(), "read-failed");
    assert_eq!(
        error.to_string(),
        format!(
            "Failed while reading '{}': the file uses the Parquet encoding ALP, which Iqleb can't read. Re-save the file without it.",
            path.display()
        )
    );
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-encoding-unsupported".to_string())
    );
    assert_eq!(field(&error, "encoding"), Some("ALP".to_string()));
}

#[test]
fn an_encoding_id_no_specification_defines_stays_a_damaged_footer() {
    let dir = tempfile::tempdir().unwrap();
    let path = with_encoding(dir.path(), 11);
    let error = assert_same_refusal(&path);
    assert_eq!(error.kind(), "invalid-data");
    assert_eq!(error.to_string(), format!("'{}' {DAMAGED}", path.display()));
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-footer-damaged".to_string())
    );
}

#[test]
fn a_fixed_length_timestamp_column_is_refused_naming_the_column() {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "flba.parquet", framed(&flba_timestamp_footer()));
    let error = assert_same_refusal(&path);
    assert_eq!(error.kind(), "read-failed");
    assert_eq!(
        error.to_string(),
        format!(
            "Failed while reading '{}': column 'stamp' stores a FIXED_LEN_BYTE_ARRAY TIMESTAMP, which Iqleb can't read. Re-save it as an INT64 timestamp in the program that wrote the file.",
            path.display()
        )
    );
    assert_eq!(
        field(&error, "detailTag"),
        Some("parquet-flba-timestamp".to_string())
    );
    assert_eq!(field(&error, "column"), Some("stamp".to_string()));
}

#[test]
fn a_footer_cut_short_is_not_taken_for_an_unsupported_feature() {
    let dir = tempfile::tempdir().unwrap();
    let footer = flba_timestamp_footer();
    let bytes = framed(&footer[..footer.len() - 14]);
    let path = common::write_file(dir.path(), "cut.parquet", bytes);
    let error = assert_same_refusal(&path);
    assert_eq!(error.kind(), "invalid-data");
    assert!(
        error.to_string().contains("the footer is damaged"),
        "{error}"
    );
    assert!(!error.to_string().contains("TIMESTAMP"));
}

#[test]
fn a_file_without_the_unsupported_features_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "ok.parquet", plain_bytes());
    let output = common::convert_to(&path, OutputFormat::Csv);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "a\n1\n2\n3\n");
}
