use crate::common::options::options_for;
use iqleb_core::{convert, inspect, OutputFormat};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

const SENTENCE: &str = "Column 'Donee' appears twice — fix the header row and try again.";

fn layout_sheet(dir: &Path) -> PathBuf {
    let path = dir.join("layout.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(1, 5, "Donee").unwrap();
    sheet.write_string(1, 6, "Donee").unwrap();
    sheet.write_string(2, 5, "Cost").unwrap();
    sheet.write_string(2, 6, "Share").unwrap();
    sheet.write_number(3, 5, 1.0).unwrap();
    sheet.write_number(3, 6, 2.0).unwrap();
    workbook.save(&path).unwrap();
    path
}

#[test]
fn a_repeated_name_in_the_first_non_empty_row_is_refused_on_convert() {
    let dir = tempfile::tempdir().unwrap();
    let book = layout_sheet(dir.path());
    let output = dir.path().join("out.csv");
    let error = convert(&book, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap_err();
    assert_eq!(error.kind(), "duplicate-column");
    assert_eq!(error.to_string(), SENTENCE);
    assert!(!output.exists());
}

#[test]
fn a_repeated_name_in_the_first_non_empty_row_is_refused_on_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let book = layout_sheet(dir.path());
    let error = inspect(&book, None).unwrap_err();
    assert_eq!(error.kind(), "duplicate-column");
    assert_eq!(error.to_string(), SENTENCE);
}
