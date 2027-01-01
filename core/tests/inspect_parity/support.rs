use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, inspect_with, ConvertOptions, ConvertReport, CsvOptions, Inspection, OutputFormat,
    SheetSelector,
};
use serde_json::{Map, Value};
use tempfile::TempDir;

pub struct Table {
    pub header: Vec<String>,
    pub cells: Vec<Vec<String>>,
    pub objects: Vec<Map<String, Value>>,
}

pub fn inspected(input: &Path, csv: &CsvOptions, sheet: Option<&str>) -> Inspection {
    let selector = sheet.map(|name| SheetSelector::Name(name.to_owned()));
    inspect_with(input, selector.as_ref(), csv).expect("inspect")
}

fn options(csv: &CsvOptions, sheet: Option<&str>, to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        csv: csv.clone(),
        sheet: sheet.map(|name| SheetSelector::Name(name.to_owned())),
        ..Default::default()
    }
}

fn converted_text(input: &Path, csv: &CsvOptions, sheet: Option<&str>, to: OutputFormat) -> String {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = dir.path().join(format!("out.{}", to.extension()));
    let report = convert(input, &output, &options(csv, sheet, to), |_| {}).expect("convert");
    let text = std::fs::read_to_string(output).expect("read output");
    if to == OutputFormat::Jsonl {
        assert_eq!(report.rows, text.lines().count() as u64, "report rows");
    }
    text
}

fn extension(input: &Path) -> &str {
    input
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
}

pub fn converted(input: &Path, csv: &CsvOptions, sheet: Option<&str>) -> Table {
    let (delimiter, to) = if extension(input) == "csv" {
        (b'\t', OutputFormat::Tsv)
    } else {
        (b',', OutputFormat::Csv)
    };
    let delimited = converted_text(input, csv, sheet, to);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .from_reader(delimited.as_bytes());
    let header = reader
        .headers()
        .expect("header")
        .iter()
        .map(str::to_owned)
        .collect();
    let cells = reader
        .records()
        .map(|record| record.expect("record").iter().map(str::to_owned).collect())
        .collect();
    let objects = if extension(input) == "jsonl" {
        serde_json::from_str(&converted_text(input, csv, sheet, OutputFormat::Json))
            .expect("JSON array")
    } else {
        converted_text(input, csv, sheet, OutputFormat::Jsonl)
            .lines()
            .map(|line| serde_json::from_str(line).expect("JSON line"))
            .collect()
    };
    Table {
        header,
        cells,
        objects,
    }
}

pub fn names(info: &Inspection) -> Vec<String> {
    info.columns
        .iter()
        .map(|column| column.name.clone())
        .collect()
}

pub fn assert_table_parity(
    input: &Path,
    csv: &CsvOptions,
    sheet: Option<&str>,
) -> (Inspection, Table) {
    let info = inspected(input, csv, sheet);
    let table = converted(input, csv, sheet);
    assert_eq!(names(&info), table.header, "column names and order");
    assert_eq!(table.cells.len(), table.objects.len(), "CSV and JSONL rows");
    if let Some(rows) = info.row_count {
        assert_eq!(rows, table.objects.len() as u64, "row count");
    }
    for object in &table.objects {
        for key in object.keys() {
            assert!(table.header.contains(key), "unreported column {key}");
        }
    }
    assert_eq!(info.sample.len(), table.cells.len().min(10), "sample rows");
    for (sampled, written) in info.sample.iter().zip(&table.cells) {
        let sampled: Vec<String> = sampled
            .iter()
            .map(|cell| cell.clone().unwrap_or_default())
            .collect();
        assert_eq!(&sampled, written, "sample cells");
    }
    (info, table)
}

pub fn assert_both_refuse(input: &Path, csv: &CsvOptions) -> (String, String) {
    let inspected = inspect_with(input, None, csv)
        .expect_err("inspect accepted")
        .to_string();
    let dir = tempfile::tempdir().expect("temp dir");
    let output = dir.path().join("out.parquet");
    let converted = convert(
        input,
        &output,
        &options(csv, None, OutputFormat::Parquet),
        |_| {},
    )
    .expect_err("convert accepted")
    .to_string();
    (inspected, converted)
}

pub(super) fn file(name: &str, bytes: &[u8]) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).expect("write input");
    (dir, path)
}

pub(super) fn converted_with_report(
    input: &Path,
    to: OutputFormat,
) -> (TempDir, PathBuf, ConvertReport) {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {}).expect("convert");
    (dir, output, report)
}

pub(super) fn converted_file(input: &Path, to: OutputFormat) -> (TempDir, PathBuf) {
    let (dir, output, _) = converted_with_report(input, to);
    (dir, output)
}
