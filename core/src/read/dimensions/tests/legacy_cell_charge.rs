use super::*;

use crate::read::dimensions::LEGACY_BYTES_PER_CELL as BYTES_PER_CELL;

fn span(cells: u64, budget: u64) -> Result<(), IqlebError> {
    reject_if_legacy_cells_oversized(Path::new("far.xlsb"), "S", cells, 0, budget)
}

#[test]
fn a_legacy_span_is_charged_ninety_six_bytes_per_cell_at_n_and_four_n_cells() {
    for cells in [1_000_000, 4_000_000] {
        let exact = cells * BYTES_PER_CELL;
        span(cells, exact).unwrap();
        assert_eq!(span(cells, exact - 32).unwrap_err().kind(), "needs-memory");
    }
}

#[test]
fn the_refusal_figure_is_the_cells_times_ninety_six() {
    let message = span(2_097_152, 192 * 1024 * 1024 - 32)
        .unwrap_err()
        .to_string();
    assert!(message.contains("2,097,152 cells"), "{message}");
    assert!(message.contains("192.0 MiB"), "{message}");
}

#[test]
fn one_million_by_twenty_cells_fit_a_four_gib_budget() {
    span(1_048_576 * 20, 4 * 1024 * 1024 * 1024).unwrap();
}

#[test]
fn a_product_or_sum_that_would_wrap_is_refused() {
    let budget = 64 * 1024 * 1024;
    assert!(span(1 << 59, budget).is_err());
}

#[test]
fn the_budget_is_taken_in_whole_thirty_two_byte_units() {
    let exact = 1_000 * BYTES_PER_CELL;
    span(1_000, exact + 31).unwrap();
    assert!(span(1_000, exact - 1).is_err());
    assert!(span(1_001, exact + 31).is_err());
}
