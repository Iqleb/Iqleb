use super::support::*;
use super::*;

#[test]
fn an_interior_repeat_run_counts_because_calamine_expands_it() {
    let body = ods_rows(&[(1, true), (500_000, false), (1, true)]);
    let (rows, columns) = ods_table_extent(&body);
    assert_eq!(rows, 500_002);
    assert_eq!(columns, 1);
}

#[test]
fn a_trailing_repeat_run_is_not_counted() {
    let body = ods_rows(&[(1, true), (1, true), (1_048_576, false)]);
    let (rows, _) = ods_table_extent(&body);
    assert_eq!(rows, 2, "trailing empties are trimmed, not materialised");
}

#[test]
fn a_wide_sheet_with_a_trailing_run_stays_under_the_ceiling() {
    let cells: String = (0..64)
        .map(|_| r#"<table:table-cell office:value-type="float" office:value="1"/>"#)
        .collect();
    let body = format!(
        "<table:table-row>{cells}</table:table-row>\
         <table:table-row table:number-rows-repeated=\"1048576\"><table:table-cell/></table:table-row>"
    );
    let (rows, columns) = ods_table_extent(&body);
    assert_eq!((rows, columns), (1, 64));
    assert!(
        rows * columns < max_excel_cells(64 * 1024 * 1024),
        "an ordinary wide sheet must not trip the guard"
    );
}

#[test]
fn a_repeat_run_over_the_ceiling_is_counted_as_such() {
    let limit = max_excel_cells(2 * 1024 * 1024 * 1024);
    let body = ods_rows(&[(1, true), (limit + 1, false), (1, true)]);
    let (rows, columns) = ods_table_extent(&body);
    assert!(
        rows.saturating_mul(columns) > limit,
        "{rows} × {columns} should exceed {limit}"
    );
}

#[test]
fn several_ods_sheets_share_one_memory_budget() {
    let budget = 32 * 1024 * 1024;
    let per_sheet = budget / ODS_CELL_BYTES / 2 + 1;
    let body = ods_rows(&[(1, true), (per_sheet - 2, false), (1, true)]);
    let extent = ods_table_extent(&body);
    let sheets = vec![("first".into(), extent), ("second".into(), extent)];

    let err = check_ods_sheets(&sheets, &ods_budget(Path::new("many.ods"), budget), budget)
        .expect_err("the combined ODS estimate must share one operation budget");
    assert_eq!(err.kind(), "needs-memory");
    assert!(err.to_string().contains("workbook (all sheets)"));
}

#[test]
fn trailing_empty_cells_do_not_widen_a_row() {
    let row = r#"<table:table-cell office:value-type="float" office:value="1"/>
                 <table:table-cell table:number-columns-repeated="16384"/>"#;
    assert_eq!(ods_row_columns(row), 1);

    let gapped = r#"<table:table-cell office:value-type="float" office:value="1"/>
                    <table:table-cell table:number-columns-repeated="9"/>
                    <table:table-cell office:value-type="float" office:value="2"/>"#;
    assert_eq!(ods_row_columns(gapped), 11);
}

#[test]
fn the_named_sheet_is_isolated_from_its_siblings() {
    let xml = format!(
        r#"<office:body><office:spreadsheet>
           <table:table table:name="small">{}</table:table>
           <table:table table:name="big">{}</table:table>
           </office:spreadsheet></office:body>"#,
        ods_rows(&[(1, true)]),
        ods_rows(&[(1, true), (5_000, false), (1, true)]),
    );

    let sheets = ods_sheets(xml.as_bytes()).unwrap();
    assert_eq!(
        sheets.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        vec!["small", "big"]
    );
    let (small_name, (small_rows, _)) = &sheets[0];
    let (big_name, (big_rows, _)) = &sheets[1];
    assert_eq!(small_name, "small");
    assert_eq!(*small_rows, 1, "must not include 'big'");
    assert_eq!(big_name, "big");
    assert_eq!(*big_rows, 5_002);
}

#[test]
fn an_empty_table_has_no_extent() {
    let body = ods_rows(&[(1_000, false)]);
    assert_eq!(ods_table_extent(&body).0, 0);
}
