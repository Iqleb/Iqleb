use super::support::*;
use super::*;

fn probes_for_every_sheet_job(utf16: bool) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_workbook(&path, utf16);
    let _shared = share_archives(std::slice::from_ref(&path));
    let jobs: Vec<_> = (1..=SHEETS)
        .map(|index| open_named_sheet(&path, index).unwrap())
        .collect();
    drop(jobs);
    probes_of(&path)
}

#[test]
fn a_shared_workbook_is_probed_for_utf16_once_for_every_sheet_job() {
    assert_eq!(probes_for_every_sheet_job(false), 1);
}

#[test]
fn a_shared_utf16_workbook_is_transcoded_once_for_every_sheet_job() {
    assert_eq!(probes_for_every_sheet_job(true), 1);
}

fn probes_when_the_run_is_armed(utf16: bool, sheets: usize) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_sheets(&path, utf16, sheets);
    let _shared = share_archives(&[]);
    crate::read::excel::sheets_by_content(&path, InputFormat::Xlsx).unwrap();
    let jobs: Vec<_> = (1..=sheets)
        .map(|index| open_named_sheet(&path, index).unwrap())
        .collect();
    drop(jobs);
    probes_of(&path)
}

#[test]
fn a_utf16_workbook_under_the_sheet_threshold_is_transcoded_once() {
    for sheets in UNDER_THRESHOLD_SHEETS {
        assert_eq!(probes_when_the_run_is_armed(true, sheets), 1, "{sheets}");
    }
}

#[test]
fn at_most_64_utf16_workbooks_are_shared_per_run() {
    let dir = tempfile::tempdir().unwrap();
    let _shared = share_archives(&[]);
    assert_eq!(books_probed_once(dir.path(), 66), 64);
}

#[test]
fn a_utf8_workbook_under_the_sheet_threshold_is_still_probed_per_job() {
    for sheets in UNDER_THRESHOLD_SHEETS {
        assert_eq!(probes_when_the_run_is_armed(false, sheets), sheets + 1);
    }
}
