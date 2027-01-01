use std::sync::Mutex;

use iqleb_core::{convert, ConvertOptions, OutputFormat};

#[allow(dead_code)]
#[path = "common/ods_book.rs"]
mod ods_book;
#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use ods_book::{deflated, document, stored};
use peak_alloc::{peak_of, TrackingAllocator};

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

static SERIAL: Mutex<()> = Mutex::new(());

const MIB: usize = 1024 * 1024;
const BUDGET_MB: usize = 512;
const COLUMNS: u64 = 1_000;
const ROWS: u64 = 1_000;

fn sheet_of(rows: u64) -> String {
    format!(
        r#"<table:table table:name="S0"><table:table-row><table:table-cell office:value-type="string"><text:p>zisdwq</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="{rows}"><table:table-cell office:value-type="string" table:number-columns-repeated="{COLUMNS}"><text:p>ujrspnuh</text:p></table:table-cell></table:table-row></table:table>"#
    )
}

fn convert_at_budget(rows: u64) -> (Result<(), iqleb_core::IqlebError>, usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = deflated(dir.path(), "book.ods", document(&sheet_of(rows)));
    let output = dir.path().join("book.csv");
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB.to_string());
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    peak_of(|| convert(&input, &output, &options, |_| {}).map(|_| ()))
}

#[test]
fn the_largest_converting_workbook_peaks_below_the_budget_and_eight_times_it_is_refused() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let (result, peak) = convert_at_budget(ROWS);
    result.unwrap();
    eprintln!("measured peak {} MiB of {BUDGET_MB} MiB", peak / MIB);
    assert!(peak < BUDGET_MB * MIB, "peak {} MiB", peak / MIB);
    let (result, refused_peak) = convert_at_budget(ROWS * 8);
    let error = result.expect_err("refused before reading");
    assert_eq!(error.kind(), "needs-memory");
    assert!(
        refused_peak < peak / 8,
        "refusal allocated {} MiB",
        refused_peak / MIB
    );
}

#[test]
fn content_past_the_pre_flight_limit_is_refused_without_holding_its_text() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let input = {
        let blank = " ".repeat(65 * MIB);
        let table = format!(r#"<table:table table:name="S">{blank}</table:table>"#);
        stored(dir.path(), "blank.ods", document(&table))
    };
    let output = dir.path().join("blank.csv");
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "128");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let (result, peak) = peak_of(|| convert(&input, &output, &options, |_| {}).map(|_| ()));
    let error = result.expect_err("content past the limit is refused");
    assert_eq!(error.kind(), "needs-memory");
    assert!(peak < 16 * MIB, "refusal allocated {} MiB", peak / MIB);
}
