use std::path::Path;

use iqleb_core::{ConvertOptions, OutputFormat, SheetSelector};
use tempfile::TempDir;

use super::{converted, fixture_copy, sweep_every_route, sweep_routes, Refusals};

const ROWS: usize = 3000;

fn check(input: &Path, options: &ConvertOptions) {
    let sweep = sweep_every_route(input, options);
    println!("{}: {sweep:?}", input.display());
}

fn csv() -> String {
    let mut text = String::from("id,name\n");
    for index in 0..ROWS {
        text.push_str(&format!("{index},name{index}\n"));
    }
    text
}

fn check_converted(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    let input = converted(dir.path(), "in.csv", csv().as_bytes(), to);
    check(&input, &ConvertOptions::default());
}

#[test]
fn xlsx_routes_clean_up() {
    check_converted(OutputFormat::Xlsx);
}

#[test]
fn ods_routes_clean_up() {
    check_converted(OutputFormat::Ods);
}

#[test]
fn xls_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    check(
        &fixture_copy(dir.path(), "xls/plain.xls"),
        &ConvertOptions::default(),
    );
}

#[test]
fn xlsb_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let options = ConvertOptions {
        sheet: Some(SheetSelector::Index(1)),
        ..ConvertOptions::default()
    };
    check(
        &fixture_copy(dir.path(), "xlsb/one_damaged_sheet.xlsb"),
        &options,
    );
}

#[test]
fn every_sheet_into_one_workbook_cleans_up() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("in.xlsx");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for name in ["one", "two", "three"] {
        let sheet = workbook.add_worksheet();
        sheet.set_name(name).unwrap();
        sheet.write(0, 0, "id").unwrap();
        for row in 1..=ROWS as u32 {
            sheet.write(row, 0, row).unwrap();
        }
    }
    workbook.save(&input).unwrap();
    let options = ConvertOptions {
        sheet: Some(SheetSelector::All),
        ..ConvertOptions::default()
    };
    let sweep = sweep_routes(&input, &options, &[OutputFormat::Ods], Refusals::Forbidden);
    println!("{}: {sweep:?}", input.display());
}
