use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

#[allow(dead_code)]
#[path = "common/ods_book.rs"]
mod ods_book;
use ods_book::{deflated, document};

static SERIAL: Mutex<()> = Mutex::new(());

const BUDGET_MB: u64 = 512;

pub struct OdsReaderGenerator {
    state: u64,
}

impl OdsReaderGenerator {
    pub fn new(seed: u64) -> Self {
        Self { state: seed | 1 }
    }

    pub fn below(&mut self, bound: u64) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state % bound
    }

    pub fn word(&mut self) -> String {
        (0..1 + self.below(8))
            .map(|_| char::from(b'a' + self.below(26) as u8))
            .collect()
    }

    pub fn beyond(&mut self, bound: u64) -> u64 {
        bound + 1 + self.below(1 << 20)
    }

    pub fn header(&mut self, columns: u64) -> String {
        let cells: String = (0..columns)
            .map(|_| {
                format!(
                    r#"<table:table-cell office:value-type="string"><text:p>{}</text:p></table:table-cell>"#,
                    self.word()
                )
            })
            .collect();
        format!("<table:table-row>{cells}</table:table-row>")
    }
}

fn write_workbook(dir: &Path, sheets: &[String]) -> PathBuf {
    let tables: String = sheets
        .iter()
        .enumerate()
        .map(|(index, rows)| format!(r#"<table:table table:name="S{index}">{rows}</table:table>"#))
        .collect();
    deflated(dir, "book.ods", document(&tables))
}

fn converted(sheets: &[String]) -> Result<(), IqlebError> {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let input = write_workbook(dir.path(), sheets);
    let output = dir.path().join("book.csv");
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB.to_string());
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).map(|_| ())
}

fn refused(result: Result<(), IqlebError>) {
    let error = result.expect_err("refused before reading");
    assert!(
        matches!(error.kind(), "needs-memory" | "invalid-data"),
        "{error}"
    );
}

fn budget_bytes() -> u64 {
    BUDGET_MB * 1024 * 1024
}

fn inline_run_sheet(generator: &mut OdsReaderGenerator, count: u64) -> String {
    format!(
        r#"{}<table:table-row><table:table-cell office:value-type="string"><text:p>{}<text:s text:c="{count}"/></text:p></table:table-cell></table:table-row>"#,
        generator.header(1),
        generator.word()
    )
}

fn repeated_cell_sheet(
    generator: &mut OdsReaderGenerator,
    cell: &str,
    columns: u64,
    rows: u64,
) -> String {
    format!(
        r#"{}<table:table-row table:number-rows-repeated="{rows}">{}</table:table-row>"#,
        generator.header(1),
        cell.replace("COLUMNS", &columns.to_string())
            .replace("WORD", &generator.word())
    )
}

const TEXT_CELL: &str = r#"<table:table-cell office:value-type="string" table:number-columns-repeated="COLUMNS"><text:p>WORD</text:p></table:table-cell>"#;
const FORMULA_CELL: &str = r#"<table:table-cell office:value-type="float" office:value="1" table:formula="of:=A1+A2" table:number-columns-repeated="COLUMNS"/>"#;
const NUMBER_CELL: &str = r#"<table:table-cell office:value-type="float" office:value="1" table:number-columns-repeated="COLUMNS"/>"#;

#[test]
fn an_inline_run_count_beyond_the_signed_range_is_refused() {
    let mut generator = OdsReaderGenerator::new(41);
    let count = generator.beyond(u64::from(u32::MAX));
    refused(converted(&[inline_run_sheet(&mut generator, count)]));
}

#[test]
fn an_inline_run_count_at_the_limit_converts_and_one_more_is_refused() {
    let mut generator = OdsReaderGenerator::new(42);
    let limit = budget_bytes() / 16;
    converted(&[inline_run_sheet(&mut generator, limit)]).unwrap();
    refused(converted(&[inline_run_sheet(&mut generator, limit * 8)]));
}

#[test]
fn repeated_text_cells_are_refused_at_eight_times_the_converting_count() {
    let mut generator = OdsReaderGenerator::new(43);
    let rows = 1_000;
    let columns = 1_000;
    converted(&[repeated_cell_sheet(
        &mut generator,
        TEXT_CELL,
        columns,
        rows,
    )])
    .unwrap();
    refused(converted(&[repeated_cell_sheet(
        &mut generator,
        TEXT_CELL,
        columns,
        rows * 8,
    )]));
}

#[test]
fn repeated_formula_cells_are_refused_at_eight_times_the_converting_count() {
    let mut generator = OdsReaderGenerator::new(44);
    let rows = 1_000;
    let columns = 1_000;
    converted(&[repeated_cell_sheet(
        &mut generator,
        FORMULA_CELL,
        columns,
        rows,
    )])
    .unwrap();
    refused(converted(&[repeated_cell_sheet(
        &mut generator,
        FORMULA_CELL,
        columns,
        rows * 8,
    )]));
}

#[test]
fn a_total_over_many_sheets_is_refused_when_each_sheet_alone_converts() {
    let mut generator = OdsReaderGenerator::new(45);
    let sheet = repeated_cell_sheet(&mut generator, NUMBER_CELL, 1_000, 1_000);
    converted(std::slice::from_ref(&sheet)).unwrap();
    refused(converted(&vec![sheet; 8]));
}
