use super::*;

const CEILING_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const CEILING_CELLS: u64 = 1 << 30;

fn check(cells: u64) -> Result<(), IqlebError> {
    reject_if_extent_oversized(Path::new("far.xlsx"), "S", cells, CEILING_BYTES)
}

#[test]
fn the_streaming_ceiling_is_two_to_the_thirtieth_cells() {
    assert_eq!(max_excel_cells(CEILING_BYTES), CEILING_CELLS);
}

#[test]
fn a_sheet_of_exactly_the_ceiling_passes_and_one_cell_more_is_refused() {
    check(CEILING_CELLS).unwrap();
    let err = check(CEILING_CELLS + 1).unwrap_err();
    assert_eq!(err.kind(), "needs-memory");
    assert_eq!(
        err.to_string(),
        "'far.xlsx' has a sheet 'S' that spans 1,073,741,825 cells, above the limit of 1,073,741,824 cells. Most of the range is empty; export the populated range."
    );
}
