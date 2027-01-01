use super::parts::{read_shared_strings, read_styles};
use super::*;

fn vanished() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.xlsx");
    (dir, path)
}

fn assert_io(error: IqlebError) {
    assert!(matches!(error, IqlebError::Io { .. }), "{error}");
}

#[test]
fn a_workbook_that_vanishes_before_its_relationships_are_read_is_an_io_error() {
    let (_dir, path) = vanished();
    assert_io(related_parts_of(&path).err().unwrap());
}

#[test]
fn a_workbook_that_vanishes_before_its_styles_are_read_is_an_io_error() {
    let (_dir, path) = vanished();
    assert_io(read_styles(&path, "xl/styles.xml").unwrap_err());
}

#[test]
fn a_workbook_that_vanishes_before_its_strings_are_read_is_an_io_error() {
    let (_dir, path) = vanished();
    assert_io(
        read_shared_strings(&path, "xl/sharedStrings.xml")
            .err()
            .unwrap(),
    );
}

#[test]
fn a_workbook_that_vanishes_before_its_sheet_is_walked_is_an_io_error() {
    let (_dir, path) = vanished();
    let result = walk_part(
        &path,
        "xl/worksheets/sheet1.xml",
        &[],
        &SharedStrings::empty(),
        false,
        RowBound::UNBOUNDED,
        u64::MAX,
        |_| Ok(()),
    );
    assert_io(result.map(drop).unwrap_err());
}

#[test]
fn a_file_that_is_not_a_zip_stays_a_read_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("text.xlsx");
    std::fs::write(&path, b"not a zip package").unwrap();
    let error = related_parts_of(&path).err().unwrap();
    assert!(matches!(error, IqlebError::ReadFailed { .. }), "{error}");
}
