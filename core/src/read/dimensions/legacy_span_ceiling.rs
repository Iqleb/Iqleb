use super::*;

const BUDGET: u64 = 64 * 1024 * 1024;

fn check(cells: u64) -> Result<(), IqlebError> {
    reject_if_legacy_cells_oversized(Path::new("far.xls"), "S", cells, 0, BUDGET)
}

#[test]
fn a_legacy_sheet_is_held_at_three_times_the_cost_of_a_streamed_one() {
    let limit = BUDGET / 96;
    check(limit).unwrap();
    let err = check(limit + 1).unwrap_err();
    assert_eq!(err.kind(), "needs-memory");
    reject_if_oversized(
        Path::new("far.xlsx"),
        "S",
        limit + 1,
        SheetMeasure::Spans,
        BUDGET,
    )
    .unwrap();
}

#[test]
fn the_legacy_refusal_names_the_cells_and_their_size() {
    let cells = BUDGET / 96 + 1;
    let message = check(cells).unwrap_err().to_string();
    assert!(message.contains("699,051 cells"), "{message}");
    assert!(message.contains("64.0 MiB"), "{message}");
}
