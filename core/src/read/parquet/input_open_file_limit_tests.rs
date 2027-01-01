use arrow::error::ArrowError;
use parquet::errors::ParquetError;
use std::path::Path;

use super::errors::{footer_error, page_error};

#[test]
fn a_footer_read_out_of_descriptors_is_an_io_failure_with_the_advice() {
    let source = std::io::Error::from_raw_os_error(if cfg!(windows) { 4 } else { 24 });
    let os_text = source.to_string();
    let error = footer_error(
        Path::new("a.parquet"),
        ParquetError::External(Box::new(source)),
    );
    assert_eq!(error.kind(), "io");
    assert!(error
        .to_string()
        .starts_with("Could not read 'a.parquet': "));
    assert!(error.to_string().contains(&os_text));
    assert!(error.to_string().contains("`ulimit -n`"));
}

#[test]
fn a_footer_read_failing_for_another_reason_stays_invalid_data() {
    let error = footer_error(
        Path::new("a.parquet"),
        ParquetError::External(Box::new(std::io::Error::other("disk"))),
    );
    assert_eq!(error.kind(), "invalid-data");
}

#[test]
fn a_page_read_out_of_descriptors_is_worded_like_the_footer_path() {
    let os_text = std::io::Error::from_raw_os_error(if cfg!(windows) { 4 } else { 24 }).to_string();
    let error = page_error(
        Path::new("a.parquet"),
        ArrowError::ParquetError(format!("External: {os_text}")),
    );
    assert_eq!(error.kind(), "io");
    let text = error.to_string();
    assert!(text.starts_with(&format!("Could not read 'a.parquet': {os_text}. ")));
    assert!(text.contains("`ulimit -n`"));
    assert!(!text.contains("External"));
}

#[test]
fn a_page_failing_for_another_reason_is_still_a_damaged_page() {
    let error = page_error(
        Path::new("a.parquet"),
        ArrowError::ParquetError("Invalid thrift".into()),
    );
    assert_eq!(error.kind(), "invalid-data");
}
