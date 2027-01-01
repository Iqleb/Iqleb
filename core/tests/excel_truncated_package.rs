use crate::common::error_fields::convert_error;
use crate::common::packages::zip_with;
use iqleb_core::{inspect, IqlebError};

const ODS_MIMETYPE: &[u8] = b"application/vnd.oasis.opendocument.spreadsheet";

fn assert_cut_package(error: &IqlebError, expected: &str, context: &str) {
    assert!(
        matches!(error, IqlebError::InvalidData { .. }),
        "{context}: {error}"
    );
    assert_eq!(error.kind(), "invalid-data", "{context}");
    let message = error.to_string();
    assert!(
        message.ends_with(&format!(
            "expected {expected}: the file is cut short or is not a ZIP package"
        )),
        "{context}: {message}"
    );
    for library_text in ["zip::", "EOCD", "Zip archive", "Failed while reading"] {
        assert!(!message.contains(library_text), "{context}: {message}");
    }
    let fields = error.fields();
    assert!(
        fields.contains(&("detailTag", "zip-package-damaged".to_string())),
        "{context}: {fields:?}"
    );
}

fn assert_every_cut_is_refused(extension: &str, expected: &str, bytes: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("cut.{extension}"));
    for length in 4..bytes.len() {
        std::fs::write(&path, &bytes[..length]).unwrap();
        let context = format!("{extension} cut at {length} of {}", bytes.len());
        assert_cut_package(&convert_error(&path), expected, &context);
        assert_cut_package(&inspect(&path, None).unwrap_err(), expected, &context);
    }
}

#[test]
fn a_truncated_xlsx_package_is_invalid_data() {
    let bytes = zip_with(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("xl/workbook.xml", b"<workbook/>"),
        ("xl/worksheets/sheet1.xml", b"<worksheet/>"),
    ]);
    assert_every_cut_is_refused("xlsx", "an Excel (.xlsx) workbook", &bytes);
}

#[test]
fn a_truncated_xlsm_package_is_invalid_data() {
    let bytes = zip_with(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("xl/workbook.xml", b"<workbook/>"),
        ("xl/vbaProject.bin", b"macro"),
    ]);
    assert_every_cut_is_refused("xlsm", "an Excel (.xlsm) workbook", &bytes);
}

#[test]
fn a_truncated_xlsb_package_is_invalid_data() {
    let bytes = zip_with(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("xl/workbook.bin", b"binary"),
    ]);
    assert_every_cut_is_refused("xlsb", "an Excel (.xlsb) workbook", &bytes);
}

#[test]
fn a_truncated_ods_package_is_invalid_data() {
    let bytes = zip_with(&[
        ("mimetype", ODS_MIMETYPE),
        ("content.xml", b"<office:document-content/>"),
        ("META-INF/manifest.xml", b"<manifest/>"),
    ]);
    assert_every_cut_is_refused("ods", "an OpenDocument (.ods) spreadsheet", &bytes);
}
