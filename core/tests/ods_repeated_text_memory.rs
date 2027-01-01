use calamine::Reader as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[allow(dead_code)]
#[path = "common/ods_book.rs"]
mod ods_book;
#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use ods_book::{deflated, document};
use peak_alloc::{peak_of, TrackingAllocator};

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

static SERIAL: Mutex<()> = Mutex::new(());

const MIB: usize = 1024 * 1024;
const COLUMNS: u32 = 500;
const ROWS: u32 = 2_000;
const PADDED_ROWS: usize = (1 << 18) / COLUMNS as usize + 1;

fn write_repeated_workbook(dir: &Path, cell: &str) -> PathBuf {
    write_workbook(
        dir,
        &format!(
            r#"<table:table-row table:number-rows-repeated="{ROWS}"><table:table-cell table:number-columns-repeated="{COLUMNS}" {cell}</table:table-row>"#
        ),
    )
}

fn write_workbook(dir: &Path, rows: &str) -> PathBuf {
    let header: String = (0..COLUMNS)
        .map(|column| {
            format!(r#"<table:table-cell office:value-type="string"><text:p>c{column}</text:p></table:table-cell>"#)
        })
        .collect();
    let table = format!(
        r#"<table:table table:name="S"><table:table-row>{header}</table:table-row>{rows}</table:table>"#
    );
    deflated(dir, "book.ods", document(&table))
}

fn convert_with_budget(
    input: &Path,
    output: &Path,
    budget_mb: usize,
) -> Result<(), iqleb_core::IqlebError> {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string());
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    iqleb_core::convert(input, output, &options, |_| {}).map(|_| ())
}

const TEXT_CELL: &str = r#"office:value-type="string"><text:p>x</text:p></table:table-cell>"#;
const NUMBER_CELL: &str = r#"office:value-type="float" office:value="1"/>"#;

#[test]
fn repeated_text_cells_are_refused_at_a_budget_equal_to_their_measured_heap_peak() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("repeated.csv");
    let input = write_repeated_workbook(dir.path(), TEXT_CELL);

    let measured = peak_of(|| convert_with_budget(&input, &output, 4096).unwrap()).1;
    assert!(measured > 50 * MIB, "measured {} MiB", measured / MIB);
    std::fs::remove_file(&output).unwrap();

    let budget_mb = measured.div_ceil(MIB);
    let (refusal, refused_peak) = peak_of(|| convert_with_budget(&input, &output, budget_mb));
    let error = refusal.expect_err("refused before reading");
    assert_eq!(error.kind(), "needs-memory");
    assert!(
        refused_peak < measured / 8,
        "refusal allocated {} MiB of {} MiB",
        refused_peak / MIB,
        measured / MIB
    );
}

const BLANK_RUN_CELL: &str = r#"/><table:table-cell office:value-type="float" office:value="1"/>"#;

fn assert_charged_at_least_measured_peak(cell: &str, columns: u64) {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("repeated.csv");
    let input = write_repeated_workbook(dir.path(), cell);

    let measured = peak_of(|| convert_with_budget(&input, &output, 4096).unwrap()).1;
    let old_charge = (columns * u64::from(ROWS + 1) * 32) as usize;
    assert!(measured > old_charge, "measured {} MiB", measured / MIB);
    std::fs::remove_file(&output).unwrap();

    let budget_mb = measured.div_ceil(MIB);
    let error = convert_with_budget(&input, &output, budget_mb).expect_err("refused");
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn repeated_numeric_cells_are_charged_at_least_their_measured_heap_peak() {
    assert_charged_at_least_measured_peak(NUMBER_CELL, u64::from(COLUMNS));
}

#[test]
fn repeated_blank_cells_are_charged_at_least_their_measured_heap_peak() {
    assert_charged_at_least_measured_peak(BLANK_RUN_CELL, u64::from(COLUMNS) + 1);
}

#[test]
fn zero_padded_cells_are_charged_at_least_their_measured_heap_peak() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("padded.csv");
    let cell = r#"<table:table-cell office:value-type="float" office:value="7"><text:p>00007</text:p></table:table-cell>"#;
    let row = format!(
        "<table:table-row>{}</table:table-row>",
        cell.repeat(COLUMNS as usize)
    );
    let input = write_workbook(dir.path(), &row.repeat(PADDED_ROWS));

    let measured = peak_of(|| convert_with_budget(&input, &output, 4096).unwrap()).1;
    std::fs::remove_file(&output).unwrap();

    let budget_mb = measured.div_ceil(MIB);
    let error = convert_with_budget(&input, &output, budget_mb)
        .expect_err(&format!("a budget of {budget_mb} MiB must be refused"));
    assert_eq!(error.kind(), "needs-memory");
}

fn stored_peak_per_cell(cell: &str) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let input = write_repeated_workbook(dir.path(), cell);
    let peak = peak_of(|| {
        let mut workbook: calamine::Ods<_> = calamine::open_workbook(&input).unwrap();
        let range = workbook.worksheet_range("S").unwrap();
        std::hint::black_box(range.get_size());
    })
    .1;
    peak as u64 / (u64::from(COLUMNS) * u64::from(ROWS + 1))
}

#[test]
fn the_flat_cell_charge_covers_the_stored_numeric_cell() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let stored = stored_peak_per_cell(NUMBER_CELL);
    assert!(
        stored <= iqleb_core::ods_charge::CELL_BYTES,
        "stored {stored}"
    );
}

#[test]
fn the_flat_and_string_charges_together_cover_the_stored_text_cell() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let stored = stored_peak_per_cell(TEXT_CELL);
    let charged = iqleb_core::ods_charge::CELL_BYTES + iqleb_core::ods_charge::STRING_BYTES;
    assert!(stored <= charged, "stored {stored}");
}

#[test]
fn the_string_charge_is_what_a_text_cell_holds_above_a_numeric_cell() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let extra = stored_peak_per_cell(TEXT_CELL) - stored_peak_per_cell(NUMBER_CELL);
    assert!(
        extra <= iqleb_core::ods_charge::STRING_BYTES,
        "extra {extra}"
    );
}
