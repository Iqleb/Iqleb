use super::errors::{column_undecodable, names_column};
use arrow::error::ArrowError;
use std::io;
use std::path::Path;

const MISSING: &str = "no-such-file.orc";

#[test]
fn a_decode_failure_names_a_column() {
    let error = ArrowError::ParseError("bad stream".into());
    assert!(names_column(Path::new(MISSING), &error));
}

#[test]
fn an_operating_system_error_keeps_its_own_refusal() {
    let error = ArrowError::IoError("read".into(), io::Error::from_raw_os_error(5));
    assert!(!names_column(Path::new(MISSING), &error));
}

#[test]
fn a_batch_over_the_element_limit_keeps_its_own_refusal() {
    let error = ArrowError::InvalidArgumentError("element limit".into());
    assert!(!names_column(Path::new(MISSING), &error));
}

#[test]
fn a_column_named_like_another_sentence_prints_verbatim() {
    let name = "the ORC reader could not decode this file; it is probably damaged";
    let text = column_undecodable(Path::new(MISSING), name.into()).to_string();
    assert!(text.contains(&format!("column '{name}'")));
    assert!(text.ends_with("; the file is probably damaged"));
}
