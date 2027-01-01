use std::path::PathBuf;

use super::check;
use crate::read::excel::xls::normalized;
use crate::read::guard::Budget;

const EARLIER_STAGE: u64 = 4096;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls/dense_block.xls")
}

fn attempt(limit: u64) -> (Result<(), String>, u64) {
    let path = fixture();
    let budget = Budget::new(&path, limit);
    let _held = budget.reserve("earlier stage", EARLIER_STAGE).unwrap();
    let outcome = normalized(&path, &budget)
        .map(drop)
        .map_err(|error| format!("{}: {error}", error.kind()));
    (outcome, budget.used())
}

#[test]
fn the_sheets_load_stays_charged_on_the_shared_budget() {
    let size = check(&fixture(), u64::MAX).unwrap();
    assert!(size > 0);
    let (outcome, used) = attempt(u64::MAX);
    outcome.unwrap();
    assert_eq!(used, EARLIER_STAGE + size);
}

#[test]
fn an_earlier_stage_leaves_less_budget_to_the_sheets_at_the_limit() {
    let size = check(&fixture(), u64::MAX).unwrap();
    let limit = (EARLIER_STAGE + size).next_multiple_of(32);
    attempt(limit).0.unwrap();
    let refusal = attempt(limit - 32).0.unwrap_err();
    assert!(refusal.starts_with("needs-memory"), "{refusal}");
    assert!(!refusal.contains("the .xls sheets"), "{refusal}");
}
