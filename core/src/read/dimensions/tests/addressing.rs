use super::*;

#[test]
fn column_letters_map_to_numbers() {
    assert_eq!(column_to_number("A"), Some(1));
    assert_eq!(column_to_number("Z"), Some(26));
    assert_eq!(column_to_number("AA"), Some(27));
    assert_eq!(column_to_number("AMJ"), Some(1024));
    assert_eq!(column_to_number("XFD"), Some(16384));
    assert_eq!(column_to_number(""), None);
    assert_eq!(column_to_number("A1"), None);
}

#[test]
fn ref_parses_into_rows_and_cols() {
    assert_eq!(parse_ref("A1:XFD1048576"), Some((1_048_576, 16_384)));
    assert_eq!(parse_ref("A1"), Some((1, 1)));
    assert_eq!(parse_ref("A1:B3"), Some((3, 2)));
    assert_eq!(parse_ref("B3:A1"), Some((3, 2)));
}

#[test]
fn garbage_ref_is_rejected() {
    assert_eq!(parse_ref(""), None);
    assert_eq!(parse_ref("nonsense"), None);
    assert_eq!(parse_ref("A0"), None);
    assert_eq!(parse_ref("1:2"), None);
}

#[test]
fn full_sheet_ref_is_over_the_ceiling() {
    let (rows, cols) = parse_ref("A1:XFD1048576").unwrap();
    let cells = rows * cols;
    assert!(cells > max_excel_cells(2 * 1024 * 1024 * 1024));
    assert_eq!(cells, 17_179_869_184);
}

#[test]
fn cell_ceiling_tracks_the_memory_budget() {
    let gib = 1024 * 1024 * 1024;
    assert_eq!(max_excel_cells(2 * gib), 67_108_864);
    assert_eq!(max_excel_cells(4 * gib), 134_217_728);
    assert_eq!(max_excel_cells(64 * 1024 * 1024), 2_097_152);
}

#[test]
fn a_sheet_estimate_uses_the_supplied_budget_and_keeps_needs_memory() {
    let gib = 1024 * 1024 * 1024;
    let cells = 70_000_000;
    let small = reject_if_oversized(
        Path::new("sales.ods"),
        "Sales",
        cells,
        SheetMeasure::Declares,
        2 * gib,
    )
    .expect_err("a 2 GiB budget must reject this grid");
    assert_eq!(small.kind(), "needs-memory");
    assert!(small.to_string().contains("above the 2.0 GiB safety limit"));

    reject_if_oversized(
        Path::new("sales.ods"),
        "Sales",
        cells,
        SheetMeasure::Declares,
        4 * gib,
    )
    .expect("the same grid fits a 4 GiB budget");
}

#[test]
fn group_digits_inserts_separators() {
    assert_eq!(group_digits(68_000_000), "68,000,000");
    assert_eq!(group_digits(1_024), "1,024");
    assert_eq!(group_digits(0), "0");
}
