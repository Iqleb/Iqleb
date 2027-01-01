use crate::excel_support::directory_entries;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use std::path::Path;

mod budgets;
mod package_members;
mod shared_strings;
mod styles;
mod workbook_part;

fn assert_refused_without_touching_the_destination(book: &Path, kind: &str) -> String {
    let inspected = inspect(book, None).expect_err("inspect must refuse");
    assert_eq!(inspected.kind(), kind, "{}", book.display());

    let output = book.with_extension("csv");
    let prior_destination = "preserved destination content";
    std::fs::write(&output, prior_destination).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let converted = convert(book, &output, &options, |_| {}).expect_err("convert must refuse");
    assert_eq!(converted.kind(), kind, "{}", book.display());

    assert_eq!(std::fs::read_to_string(&output).unwrap(), prior_destination);
    assert!(!directory_entries(book.parent().unwrap())
        .iter()
        .any(|entry| entry.contains("iqleb-tmp") || entry.ends_with(".tmp")));
    inspected.to_string()
}
