use std::path::PathBuf;

use super::check;
use crate::read::dimensions::XLS_BYTES_PER_CELL as BYTES_PER_CELL;

const SPAN_CELLS: u64 = 20 * 250;
const FIXTURE_TEXT_ALLOWANCE: u64 = 32 * 1024;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls/dense_block.xls")
}

#[test]
fn a_span_that_fits_at_the_legacy_cost_per_cell_is_accepted() {
    check(
        &fixture(),
        SPAN_CELLS * BYTES_PER_CELL + FIXTURE_TEXT_ALLOWANCE,
    )
    .unwrap();
}

#[test]
fn a_span_that_fits_only_at_half_the_legacy_cost_per_cell_is_refused() {
    for budget in [300_000, SPAN_CELLS * BYTES_PER_CELL - 1] {
        let error = check(&fixture(), budget).unwrap_err();
        assert_eq!(error.kind(), "needs-memory", "{budget}");
    }
}
