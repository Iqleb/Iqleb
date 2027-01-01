use crate::common::csv_text::csv_text;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;

fn package(path: &Path, mimetype: &[u8]) {
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(mimetype).unwrap();
    writer.start_file("a.txt", stored).unwrap();
    writer.write_all(b"unrelated").unwrap();
    writer.finish().unwrap();
}

#[test]
fn a_package_whose_mimetype_is_cut_inside_a_character_holds_no_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("cut.ods");
    let mut mimetype = "a".repeat(127).into_bytes();
    mimetype.extend("é".as_bytes());
    mimetype.extend(b"b".repeat(20));
    package(&book, &mimetype);
    let error = csv_text(&book).unwrap_err();
    assert!(error.to_string().ends_with("holds no workbook"), "{error}");
}

#[test]
fn a_package_with_a_plain_mimetype_holds_no_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("plain.ods");
    package(&book, b"text/plain");
    assert!(csv_text(&book)
        .unwrap_err()
        .to_string()
        .ends_with("holds no workbook"));
}

#[test]
fn a_package_whose_mimetype_fails_its_checksum_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("crc.ods");
    package(&book, b"application/vnd.oasis.opendocument.spreadsheet");
    let start = {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&book).unwrap()).unwrap();
        let entry = archive.by_name("mimetype").unwrap();
        entry.data_start().unwrap() as usize
    };
    let mut bytes = std::fs::read(&book).unwrap();
    bytes[start + 3] ^= 0xFF;
    std::fs::write(&book, bytes).unwrap();
    let error = csv_text(&book).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().ends_with("it is probably damaged"),
        "{error}"
    );
}
