use super::errors::library_refusal;
use arrow::error::ArrowError;
use std::path::Path;

#[test]
fn a_buffer_read_out_of_descriptors_carries_the_advice() {
    let source = std::io::Error::from_raw_os_error(if cfg!(windows) { 4 } else { 24 });
    let error = library_refusal(
        Path::new("a.arrow"),
        ArrowError::IoError("read".into(), source),
    );
    assert_eq!(error.kind(), "io");
    assert!(error.to_string().contains("`ulimit -n`"));
}
