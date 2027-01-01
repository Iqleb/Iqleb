use super::support::*;
use crate::common::options::options_for;
use crate::common::to_markdown;
use iqleb_core::{convert_to_writer, IqlebError, OutputFormat};
use std::fs;
use std::io::Write;

#[test]
fn file_and_stdout_routes_agree_byte_for_byte() {
    let (_temp, input) = fixture();
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("representative.md");
    to_markdown(&input, &output).expect("file route");

    let mut piped = Vec::new();
    let options = options_for(OutputFormat::Markdown);
    convert_to_writer(&input, &options, &mut piped, |_| {}).expect("stdout route");

    assert_eq!(fs::read(&output).unwrap(), piped);
}

#[test]
fn a_refused_docx_preserves_an_existing_destination() {
    let output_dir = tempfile::tempdir().expect("output dir");
    let input = output_dir.path().join("corrupt.docx");
    fs::write(&input, b"PK\x03\x04truncated").expect("write corrupt fixture");
    let output = output_dir.path().join("corrupt.md");
    fs::write(&output, "old output").expect("seed existing destination");

    let error = to_markdown(&input, &output).expect_err("a corrupt DOCX package must be refused");

    assert_eq!(error.kind(), "document-refused");
    assert!(matches!(
        error,
        IqlebError::DocumentRefused {
            code: "malformed",
            ..
        }
    ));
    assert_eq!(fs::read_to_string(&output).unwrap(), "old output");
}

#[test]
fn a_full_stdout_is_a_write_failure() {
    struct FullDisk;

    impl Write for FullDisk {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
        }
    }

    let (_temp, input) = fixture();
    let options = options_for(OutputFormat::Markdown);
    let error = convert_to_writer(&input, &options, &mut FullDisk, |_| {}).unwrap_err();

    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(error.to_string().contains("standard output"), "{error}");
}
