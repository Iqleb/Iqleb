use crate::excel_support::{hand_built_sheet, write_hand_built_workbook};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

#[test]
fn a_far_cell_is_refused_as_a_cell_bound() {
    let dir = tempfile::tempdir().unwrap();
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row><row r="1048576"><c r="XFD1048576"><v>1</v></c></row>"#;
    let book = write_hand_built_workbook(dir.path(), "far", &hand_built_sheet("", rows));
    let expected = format!("'{}' has a sheet 'Sales' that spans 17,179,869,184 cells, above the limit of 1,073,741,824 cells. Most of the range is empty; export the populated range.", book.display());
    let output = dir.path().join("far.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    for error in [
        inspect(&book, None).unwrap_err(),
        convert(&book, &output, &options, |_| {}).unwrap_err(),
    ] {
        assert_eq!(error.kind(), "needs-memory");
        assert_eq!(error.to_string(), expected);
    }
    assert!(!output.exists());
}
