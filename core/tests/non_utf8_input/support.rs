pub(super) use crate::common::error_fields::field_in as field;
use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

pub(super) fn cp1252_row(name: &str) -> Vec<u8> {
    name.chars()
        .map(|c| match c {
            'ë' => 0xEB,
            'é' => 0xE9,
            other => other as u8,
        })
        .collect()
}

pub(super) fn fails_to_convert(input: &Path) -> IqlebError {
    let output = input.with_extension("out.csv");
    convert(input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("a non-UTF-8 input must be refused")
}

pub(super) fn assert_not_utf8(err: &IqlebError, encoding_word: &str) {
    assert_not_utf8_tagged(err, encoding_word, "not-utf8");
}

pub(super) fn assert_not_utf8_tagged(err: &IqlebError, encoding_word: &str, tag: &str) {
    assert_eq!(err.kind(), "invalid-data", "{err}");
    let fields = err.fields();
    assert_eq!(field(&fields, "detailTag"), Some(tag), "{err}");
    let message = err.to_string();
    assert!(message.contains(encoding_word), "{message}");
    assert!(message.contains("re-save the file as UTF-8"), "{message}");
    assert!(!message.contains("Csv error"), "{message}");
}

pub(super) fn assert_refused_the_same_by_convert_and_inspect(
    name: &str,
    bytes: Vec<u8>,
) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, bytes);
    let converted = fails_to_convert(&input);
    let inspected = iqleb_core::inspect(&input, None).expect_err("inspect must refuse");
    assert_eq!(
        converted.to_string(),
        inspected.to_string().replace("inspect", "convert")
    );
    converted
}

pub(super) fn convert_text(name: &str, bytes: Vec<u8>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, bytes);
    let output = input.with_extension("out.csv");
    let options = options_for(OutputFormat::Csv);
    convert(&input, &output, &options, |_| {}).unwrap_or_else(|e| panic!("{name}: {e}"));
    std::fs::read_to_string(output).unwrap()
}
