use super::support::*;
use super::*;

#[test]
fn a_shared_workbook_is_parsed_once_for_every_sheet_job() {
    assert_eq!(counted_for_sheet_jobs(SHEETS, true, parses_of), 1);
}

#[test]
fn an_unshared_workbook_is_parsed_per_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_workbook(&path, false);
    open_named_sheet(&path, 1).unwrap();
    assert!(parses_of(&path) > 1);
}

#[test]
fn sharing_ends_when_the_guard_drops() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_workbook(&path, false);
    drop(share_archives(std::slice::from_ref(&path)));
    let before = parses_of(&path);
    open(&path).unwrap();
    assert_eq!(parses_of(&path), before + 1);
}
