use iqleb_core::{
    detected_encoding, encoding_in_use, CodePage, CsvOptions, InputEncoding, InputFormat,
};
use std::path::{Path, PathBuf};

fn written(dir: &Path, bytes: &[u8]) -> PathBuf {
    let path = dir.join("data.csv");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn detected(bytes: &[u8]) -> Option<InputEncoding> {
    let dir = tempfile::tempdir().unwrap();
    let path = written(dir.path(), bytes);
    let csv = CsvOptions {
        detect_encoding: true,
        ..Default::default()
    };
    detected_encoding(&path, InputFormat::Csv, &csv)
}

#[test]
fn only_delimited_formats_report_an_encoding_in_use() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(dir.path(), b"a,b\n1,2\n");
    let csv = CsvOptions::default();
    assert_eq!(
        encoding_in_use(&path, InputFormat::Csv, &csv),
        Some(InputEncoding::Utf8)
    );
    assert_eq!(encoding_in_use(&path, InputFormat::Json, &csv), None);
}

#[test]
fn windows_1252_is_detected_past_the_first_half_of_the_sample() {
    let mut bytes = b"a,b\n".to_vec();
    bytes.extend(b"1,2\n".repeat(10_000));
    bytes.extend(b"caf\xE9,2\n");
    assert_eq!(detected(&bytes), Some(InputEncoding::Windows1252));
}

#[test]
fn icelandic_capitals_between_letters_are_not_taken_for_windows_1252() {
    for byte in [0xD0, 0xDD] {
        let text = [b"name\nab".as_slice(), &[byte], b"cd\n"].concat();
        assert_eq!(detected(&text), None, "{byte:X}");
    }
}

#[test]
fn arabic_punctuation_belongs_to_an_arabic_run() {
    let text = b"name\n\xC7\xE1\xC8\xC7\xC8\xBF\n";
    assert_eq!(
        detected(text),
        Some(InputEncoding::CodePage(CodePage::Windows1256))
    );
}
