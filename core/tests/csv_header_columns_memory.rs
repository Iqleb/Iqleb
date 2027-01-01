#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iqleb_core::{ConvertOptions, OutputFormat};

static SERIAL: Mutex<()> = Mutex::new(());
#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const COLUMN_LIMIT: usize = 104_857;
const REFUSAL_PEAK_BOUND: usize = 32 * 1024 * 1024;
const N: usize = 640_000;

fn with_large_host_budget() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "1000000"));
}

fn csv_with_header_fields(dir: &Path, name: &str, fields: usize, delimiter: char) -> PathBuf {
    let delimiters = delimiter.to_string().repeat(fields - 1);
    let path = dir.join(name);
    std::fs::write(&path, format!("{delimiters}\n{delimiters}\n")).unwrap();
    path
}

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn assert_refused_within_bound(columns: usize, name: &str, delimiter: char) {
    let _serial = serial();
    with_large_host_budget();
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_header_fields(dir.path(), name, columns, delimiter);
    let (inspected, inspect_peak) = peak_of(|| iqleb_core::inspect(&input, None));
    let error = inspected.expect_err("inspect refuses");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(inspect_peak < REFUSAL_PEAK_BOUND, "inspect {inspect_peak}");
    let output = dir.path().join("out.arrow");
    let options = ConvertOptions {
        to: OutputFormat::Arrow,
        ..Default::default()
    };
    let (converted, convert_peak) =
        peak_of(|| iqleb_core::convert(&input, &output, &options, |_| {}));
    let error = converted.expect_err("convert refuses");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(convert_peak < REFUSAL_PEAK_BOUND, "convert {convert_peak}");
}

#[test]
fn a_csv_header_of_n_fields_is_refused_within_the_bound() {
    assert_refused_within_bound(N, "n.csv", ',');
}

#[test]
fn a_csv_header_of_8n_fields_is_refused_within_the_same_bound() {
    assert_refused_within_bound(8 * N, "n8.csv", ',');
}

#[test]
fn a_tsv_header_of_8n_fields_is_refused_within_the_same_bound() {
    assert_refused_within_bound(8 * N, "n8.tsv", '\t');
}

#[test]
fn a_header_at_the_column_limit_is_read_and_one_past_it_is_refused() {
    let _serial = serial();
    with_large_host_budget();
    let dir = tempfile::tempdir().unwrap();
    let at = csv_with_header_fields(dir.path(), "at.csv", COLUMN_LIMIT, ',');
    let (inspected, _) = peak_of(|| iqleb_core::inspect(&at, None));
    let inspected = inspected.expect("limit columns are read");
    assert_eq!(inspected.columns.len(), COLUMN_LIMIT);
    let past = csv_with_header_fields(dir.path(), "past.csv", COLUMN_LIMIT + 1, ',');
    let (past_result, _) = peak_of(|| iqleb_core::inspect(&past, None));
    let error = past_result.expect_err("limit + 1 is refused");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(error.to_string().contains("104,858"), "{error}");
}

const COLUMN_STATE_BYTES: usize = 5 * 1024;

fn table_with_named_columns(
    dir: &Path,
    columns: usize,
    delimiter: &str,
    extension: &str,
) -> PathBuf {
    let names = (0..columns)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(delimiter);
    let row = vec!["1"; columns].join(delimiter);
    let path = dir.join("named").with_extension(extension);
    std::fs::write(&path, format!("{names}\n{row}\n")).unwrap();
    path
}

fn assert_writer_within_charge(to: OutputFormat, columns: usize) {
    let _serial = serial();
    with_large_host_budget();
    let dir = tempfile::tempdir().unwrap();
    let (delimiter, extension) = match to {
        OutputFormat::Csv => ("\t", "tsv"),
        _ => (",", "csv"),
    };
    let input = table_with_named_columns(dir.path(), columns, delimiter, extension);
    let (inspected, inspect_peak) = peak_of(|| iqleb_core::inspect(&input, None));
    inspected.expect("inspect reads the header");
    let output = dir.path().join("out").with_extension(to.extension());
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let (converted, convert_peak) =
        peak_of(|| iqleb_core::convert(&input, &output, &options, |_| {}));
    converted.expect("convert writes the table");
    assert!(
        inspect_peak / columns <= COLUMN_STATE_BYTES,
        "inspect {inspect_peak}"
    );
    assert!(
        convert_peak / columns <= COLUMN_STATE_BYTES,
        "convert {convert_peak}"
    );
}

#[test]
fn a_csv_at_the_column_limit_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Csv, COLUMN_LIMIT);
}

#[test]
fn a_tsv_at_the_column_limit_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Tsv, COLUMN_LIMIT);
}

#[test]
fn an_arrow_ipc_table_of_70000_columns_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Arrow, 70_000);
}

#[test]
fn a_parquet_table_of_55512_columns_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Parquet, 55_512);
}

#[test]
fn an_xlsx_table_of_16384_columns_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Xlsx, 16_384);
}

#[test]
fn an_ods_table_of_16384_columns_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Ods, 16_384);
}

#[test]
fn a_json_table_of_4096_columns_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Json, 4_096);
}

#[test]
fn a_jsonl_table_of_4096_columns_converts_within_the_charge_per_column() {
    assert_writer_within_charge(OutputFormat::Jsonl, 4_096);
}
