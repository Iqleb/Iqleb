use super::charge_tests::{record, sheet};
use super::cumulative_tests::{package, refused};
use super::normalize;
use crate::read::dimensions::{LEGACY_BYTES_PER_CELL, XLS_FORMULA_BYTES, XLS_TEXT_COPIES};
use crate::read::guard::Budget;

const FORMULA_NUMBER: u16 = 0x09;
const FORMULA_BODY: usize = 64;
const SHARED: u64 = 4096;

fn formula_sheet(formulas: u32) -> Vec<u8> {
    sheet(formulas, 1, |column| {
        let mut body = column.to_le_bytes().to_vec();
        body.resize(FORMULA_BODY, 0);
        record(FORMULA_NUMBER, &body)
    })
}

fn formula_size(formulas: u64) -> u64 {
    formulas * (LEGACY_BYTES_PER_CELL + XLS_FORMULA_BYTES + FORMULA_BODY as u64 * XLS_TEXT_COPIES)
}

fn charged(formulas: u32, reserved: u64) -> (u64, u64) {
    let dir = tempfile::tempdir().unwrap();
    let path = package(dir.path(), &[formula_sheet(formulas)]);
    let budget = Budget::new(&path, u64::MAX);
    let _held = budget.reserve("earlier stage", reserved).unwrap();
    normalize(&path, &budget).unwrap();
    (budget.used() - reserved, budget.used())
}

#[test]
fn a_formula_cell_is_priced_by_its_kind_and_record_bytes_at_the_limit() {
    let sheets = [formula_sheet(10)];
    let exact = formula_size(10);
    assert_eq!(exact % 32, 0);
    assert!(!refused(&sheets, exact));
    assert!(refused(&sheets, exact - 32));
}

#[test]
fn the_formula_charge_at_eight_n_is_eight_times_the_charge_at_n() {
    let (at_n, _) = charged(25, 0);
    let (at_eight_n, _) = charged(200, 0);
    assert_eq!(at_n, formula_size(25));
    assert_eq!(at_eight_n, 8 * at_n);
}

#[test]
fn the_charge_stays_held_on_the_shared_budget_after_normalization() {
    let (charge, used) = charged(10, SHARED);
    assert_eq!(charge, formula_size(10));
    assert_eq!(used, SHARED + formula_size(10));
}

#[test]
fn an_earlier_stage_leaves_less_budget_to_the_sheets_at_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = package(dir.path(), &[formula_sheet(10)]);
    let size = formula_size(10);
    let attempt = |limit: u64| {
        let budget = Budget::new(&path, limit);
        let _held = budget.reserve("earlier stage", SHARED).unwrap();
        normalize(&path, &budget)
    };
    attempt(SHARED + size).unwrap();
    assert_eq!(
        attempt(SHARED + size - 32).unwrap_err().kind(),
        "needs-memory"
    );
}
