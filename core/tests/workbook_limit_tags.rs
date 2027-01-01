#![cfg(target_os = "linux")]

use crate::common::csv_text::csv_text;
use crate::excel_legacy_allocation::xlsb_with_sheet;

#[test]
fn an_xlsb_cell_beyond_the_last_excel_column_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let path = xlsb_with_sheet(dir.path(), "wide.xlsb", &[(0, 0), (0, 16_384)]);
    let error = csv_text(&path).unwrap_err();
    assert!(
        error.to_string().contains("columns a sheet can hold"),
        "{error}"
    );
    assert!(error
        .fields()
        .contains(&("detailTag", "workbook-over-limit".to_string())));
}
