use crate::common::error_fields::convert_error;
use iqleb_core::{inspect, sheet_names, IqlebError};
use std::path::{Path, PathBuf};

const MESSAGE: &str = "the Excel reader could not decode this file; it is probably damaged";
const CHARTED_XLS: &str = "chart-sheets/charted.xls";
const CHARTED_XLSB: &str = "chart-sheets/charted.xlsb";
const SHARED_STRINGS_NAME_BYTE: usize = 10010;

fn flipped(dir: &Path, fixture: &str, name: &str, offset: usize) -> PathBuf {
    let mut bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(fixture),
    )
    .unwrap();
    bytes[offset] = 0xFF;
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn assert_contained(error: &IqlebError, name: &str, expected: &str) {
    assert!(matches!(error, IqlebError::InvalidData { .. }), "{error}");
    assert_eq!(error.kind(), "invalid-data");
    let message = error.to_string();
    assert!(message.contains(name), "{message}");
    assert!(
        message.ends_with(&format!("expected {expected}: {MESSAGE}")),
        "{message}"
    );
    let fields = error.fields();
    assert!(
        fields.contains(&("detailTag", "excel-undecodable".to_string())),
        "{fields:?}"
    );
    assert!(
        fields.iter().all(|(_, value)| !value.contains("calamine")),
        "{fields:?}"
    );
}

#[test]
fn a_panic_while_opening_an_xls_is_a_contained_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = flipped(dir.path(), CHARTED_XLS, "x4.xls", 4235);
    assert_contained(&convert_error(&path), "x4.xls", "XLS");
    assert_contained(&inspect(&path, None).unwrap_err(), "x4.xls", "XLS");
    assert_contained(&sheet_names(&path).unwrap_err(), "x4.xls", "XLS");
}

#[test]
fn a_flipped_boundsheet_position_in_an_xls_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = flipped(dir.path(), CHARTED_XLS, "x3.xls", 12599);
    for error in [
        convert_error(&path),
        inspect(&path, None).unwrap_err(),
        sheet_names(&path).unwrap_err(),
    ] {
        let message = error.to_string();
        assert!(message.contains("invalid-data"), "{message}");
        assert!(
            message.contains("the BOUNDSHEET record with id 0x0085 at offset"),
            "{message}"
        );
        assert!(!message.contains("damaged"), "{message}");
    }
}

#[test]
fn a_panic_while_opening_an_xlsb_is_a_contained_error() {
    let dir = tempfile::tempdir().unwrap();
    let name = "b3.xlsb";
    let path = flipped(dir.path(), CHARTED_XLSB, name, 1936);
    assert_contained(&convert_error(&path), name, "XLSB");
    assert_contained(&inspect(&path, None).unwrap_err(), name, "XLSB");
    assert_contained(&sheet_names(&path).unwrap_err(), name, "XLSB");
}

#[test]
fn a_panic_while_reading_an_xlsb_sheet_is_a_contained_error() {
    let dir = tempfile::tempdir().unwrap();
    let name = "strings.xlsb";
    let path = flipped(dir.path(), CHARTED_XLSB, name, SHARED_STRINGS_NAME_BYTE);
    assert_eq!(sheet_names(&path).unwrap(), ["Data"]);
    assert_contained(&convert_error(&path), name, "XLSB");
    assert_contained(&inspect(&path, None).unwrap_err(), name, "XLSB");
}

#[test]
fn a_damaged_cell_record_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = flipped(dir.path(), CHARTED_XLSB, "b2.xlsb", 3058);
    let message = convert_error(&path).to_string();
    assert!(message.contains("b2.xlsb"), "{message}");
    assert!(!message.contains("internal error"), "{message}");
}
