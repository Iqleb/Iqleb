use std::path::PathBuf;

use super::check;
use super::strings::{step, Step, MAX_CONTINUATIONS};

use super::book_tests::xls_book;

const SST: u16 = 0x00FC;
const CONTINUE: u16 = 0x003C;
const EXT_SST: u16 = 0x00FF;
const BUDGET: u64 = 1 << 30;

fn book(runs: &[(Vec<u8>, usize, &[u8])]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = xls_book::write_xls_runs(dir.path(), "runs.xls", "a", runs);
    (dir, path)
}

fn table() -> Vec<u8> {
    xls_book::sst_record("ok")
}

fn ext_sst() -> Vec<u8> {
    xls_book::record(EXT_SST, &[0, 0])
}

#[test]
fn a_string_table_record_always_starts_a_run() {
    assert_eq!(step(SST, 0), Step::Take);
    assert_eq!(step(SST, MAX_CONTINUATIONS + 5), Step::Take);
}

#[test]
fn a_continuation_with_no_run_open_is_not_counted() {
    assert_eq!(step(CONTINUE, 0), Step::Skip);
}

#[test]
fn a_record_of_another_kind_is_not_counted() {
    assert_eq!(step(EXT_SST, 1), Step::Skip);
    assert_eq!(step(0x0085, 0), Step::Skip);
}

#[test]
fn the_last_continuation_inside_the_limit_is_taken() {
    assert_eq!(step(CONTINUE, MAX_CONTINUATIONS), Step::Take);
}

#[test]
fn the_first_continuation_past_the_limit_crowds_the_run() {
    assert_eq!(step(CONTINUE, MAX_CONTINUATIONS + 1), Step::Crowded);
}

#[test]
fn a_run_of_exactly_the_limit_passes_the_guard() {
    let (_dir, path) = book(&[(table(), MAX_CONTINUATIONS, &[])]);
    check(&path, BUDGET).unwrap();
}

#[test]
fn a_run_one_past_the_limit_is_refused_naming_the_limit() {
    let (_dir, path) = book(&[(table(), MAX_CONTINUATIONS + 1, &[])]);
    let error = check(&path, BUDGET).unwrap_err();
    assert_eq!(error.kind(), "invalid-data");
    assert!(
        error.to_string().contains("32,768 CONTINUE records"),
        "{error}"
    );
}

#[test]
fn tiny_non_empty_continuations_are_counted_like_empty_ones() {
    let (_dir, path) = book(&[(table(), MAX_CONTINUATIONS + 1, &[0])]);
    assert!(check(&path, BUDGET).is_err());
}

#[test]
fn the_limit_covers_all_string_tables_of_the_workbook_together() {
    for (first, second) in [
        (MAX_CONTINUATIONS, MAX_CONTINUATIONS),
        (MAX_CONTINUATIONS / 2, MAX_CONTINUATIONS / 2 + 1),
    ] {
        let (_dir, path) = book(&[(table(), first, &[]), (table(), second, &[])]);
        let error = check(&path, BUDGET).unwrap_err();
        assert_eq!(error.kind(), "invalid-data");
        assert!(
            error.to_string().contains("32,768 CONTINUE records"),
            "{error}"
        );
    }
}

#[test]
fn string_tables_that_reach_the_limit_together_pass_the_guard() {
    let half = MAX_CONTINUATIONS / 2;
    let (_dir, path) = book(&[(table(), half, &[]), (table(), half, &[])]);
    check(&path, BUDGET).unwrap();
}

#[test]
fn continuations_after_another_record_are_not_counted() {
    let (_dir, path) = book(&[(ext_sst(), MAX_CONTINUATIONS * 4, &[])]);
    check(&path, BUDGET).unwrap();
}

#[test]
fn continuations_after_a_string_table_and_another_record_count_only_from_the_table() {
    let (_dir, path) = book(&[
        (table(), MAX_CONTINUATIONS, &[]),
        (ext_sst(), MAX_CONTINUATIONS, &[]),
    ]);
    check(&path, BUDGET).unwrap();
}

#[test]
fn the_limit_is_thirty_two_thousand_seven_hundred_and_sixty_eight() {
    assert_eq!(MAX_CONTINUATIONS, 32_768);
}
