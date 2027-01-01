use super::*;

const BUDGET: u64 = 64 * 1024 * 1024;

fn streamed(cells: u64, text: u64) -> Result<(), IqlebError> {
    reject_if_ods_load_oversized(
        Path::new("far.ods"),
        "S",
        OdsLoad {
            cells,
            text,
            ..OdsLoad::default()
        },
        SheetMeasure::Declares,
        BUDGET,
    )
}

fn legacy(cells: u64) -> Result<(), IqlebError> {
    reject_if_legacy_cells_oversized(Path::new("far.xls"), "S", cells, 0, BUDGET)
}

#[test]
fn text_is_charged_three_times_next_to_the_ods_bytes_per_cell() {
    let cells = 1_000;
    let text = (BUDGET - cells * ODS_CELL_BYTES) / 3;
    streamed(cells, text).unwrap();
    assert_eq!(
        streamed(cells, text + 1).unwrap_err().kind(),
        "needs-memory"
    );
}

#[test]
fn without_text_the_cell_limits_are_unchanged() {
    streamed(BUDGET / ODS_CELL_BYTES, 0).unwrap();
    assert!(streamed(BUDGET / ODS_CELL_BYTES + 1, 0).is_err());
    legacy(BUDGET / 96).unwrap();
    assert!(legacy(BUDGET / 96 + 1).is_err());
}

#[test]
fn the_refusal_names_the_cells_and_the_charged_size() {
    let message = streamed(10, BUDGET).unwrap_err().to_string();
    assert!(message.contains("sheet 'S' declares 10 cells"), "{message}");
    assert!(message.contains("~192.1 MiB"), "{message}");
    assert!(message.contains("64.0 MiB"), "{message}");
    let message = legacy(BUDGET).unwrap_err().to_string();
    assert!(message.contains("spans 67,108,864 cells"), "{message}");
}

#[test]
fn a_huge_text_total_saturates_instead_of_wrapping() {
    assert!(streamed(1, u64::MAX).is_err());
    assert!(legacy(u64::MAX).is_err());
}

#[test]
fn a_cell_count_that_would_wrap_when_multiplied_is_refused() {
    let wraps = 1_u64 << 59;
    assert!(reject_if_oversized(
        Path::new("far.ods"),
        "S",
        wraps,
        SheetMeasure::Declares,
        BUDGET
    )
    .is_err());
    assert!(streamed(wraps, 0).is_err());
    assert!(legacy(wraps >> 1).is_err());
}
