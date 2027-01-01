use std::path::{Path, PathBuf};

use iqleb_core::{convert, sheets, ConvertOptions, OutputFormat};
use rust_xlsxwriter::Workbook;

const NAMES: [&str; 4] = ["Plain", "_x000D_", "a_x0041_b", "_x00ZZ_"];

fn book(dir: &Path) -> PathBuf {
    let mut workbook = Workbook::new();
    for name in NAMES {
        let sheet = workbook.add_worksheet();
        sheet.set_name(name).unwrap();
        sheet.write_string(0, 0, "sheet").unwrap();
        sheet.write_string(1, 0, format!("in {name}")).unwrap();
    }
    let path = dir.join("book.xlsx");
    workbook.save(&path).unwrap();
    path
}

fn csv_of(input: &Path, sheet: &str) -> Result<String, String> {
    let output = input.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some(sheet.parse().unwrap()),
        ..ConvertOptions::default()
    };
    convert(input, &output, &options, |_| {})
        .map(|_| std::fs::read_to_string(&output).unwrap())
        .map_err(|error| error.to_string())
}

#[test]
fn a_sheet_is_listed_and_selected_by_the_name_it_was_written_with() {
    let dir = tempfile::tempdir().unwrap();
    let input = book(dir.path());
    let listed: Vec<String> = sheets(&input)
        .unwrap()
        .into_iter()
        .map(|sheet| sheet.name)
        .collect();
    assert_eq!(listed, NAMES);
    for name in NAMES {
        assert_eq!(csv_of(&input, name).unwrap(), format!("sheet\nin {name}\n"));
    }
}

#[test]
fn a_missing_sheet_lists_the_names_without_their_escapes() {
    let dir = tempfile::tempdir().unwrap();
    let input = book(dir.path());
    let message = csv_of(&input, "Nope").unwrap_err();
    assert!(message.contains("a_x0041_b"), "{message}");
    assert!(!message.contains("x005"), "{message}");
}
