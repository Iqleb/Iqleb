use crate::common::csv_text::csv_text as csv;
use std::path::{Path, PathBuf};

use iqleb_core::inspect;

use crate::common::xls_book::{record, sst_record, write_xls_runs};

const LIMIT: usize = 32_768;
const MODEST: usize = 4_096;

fn crowded(count: usize) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = write_xls_runs(
        dir.path(),
        "crowded.xls",
        "a",
        &[(sst_record("ok"), count, &[])],
    );
    (dir, path)
}

fn assert_refused(path: &Path) {
    let error = inspect(path, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().contains("32,768 CONTINUE records"),
        "{error}"
    );
    let error = csv(path).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(!path.with_extension("csv").exists());
}

#[test]
fn a_string_table_followed_by_more_continuations_than_the_limit_is_refused() {
    let (_dir, path) = crowded(LIMIT + 1);
    assert_refused(&path);
}

#[test]
fn a_far_larger_run_is_refused() {
    let (_dir, path) = crowded(4 * LIMIT);
    assert_refused(&path);
}

#[test]
fn a_modest_run_of_continuations_converts() {
    let (_dir, path) = crowded(MODEST);
    assert!(csv(&path).is_ok());
}

#[test]
fn a_sheet_named_with_another_sentence_does_not_change_the_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let runs = [(sst_record("ok"), LIMIT + 1, &[][..])];
    let path = write_xls_runs(dir.path(), "named.xls", "its sheet offsets overlap", &runs);
    assert_refused(&path);
}

#[test]
fn a_workbook_with_trailing_bytes_converts_as_before() {
    let (_dir, path) = crowded(MODEST);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend([0u8; 1024]);
    std::fs::write(&path, bytes).unwrap();
    assert!(inspect(&path, None).is_ok());
}

#[test]
fn continuations_after_another_record_are_not_a_string_table_run() {
    let dir = tempfile::tempdir().unwrap();
    let runs = [
        (sst_record("ok"), 0, &[][..]),
        (record(0x00FF, &[0, 0]), 4 * LIMIT, &[][..]),
    ];
    let path = write_xls_runs(dir.path(), "orphans.xls", "a", &runs);
    assert!(inspect(&path, None).is_ok());
}

#[test]
fn a_string_split_over_a_continuation_with_a_width_flip_converts() {
    let dir = tempfile::tempdir().unwrap();
    let body = [1, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, b'a', b'b'];
    let mut table = record(0x00FC, &body);
    table.extend(record(0x003C, &[1, b'c', 0, b'd', 0, b'e', 0]));
    let path = write_xls_runs(dir.path(), "split.xls", "a", &[(table, 0, &[][..])]);
    assert!(csv(&path).unwrap().contains("abcde"));
}

#[test]
fn an_unreadable_path_keeps_its_own_error() {
    let dir = tempfile::tempdir().unwrap();
    let error = inspect(dir.path(), None).unwrap_err();
    assert!(!error.to_string().contains("CONTINUE records"), "{error}");
}
