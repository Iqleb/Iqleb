#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use iqleb_core::{ConvertOptions, OutputFormat};

static SERIAL: Mutex<()> = Mutex::new(());
#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const BUDGET_MIB: usize = 400;
const NAME_COPIES: usize = 9;
const COLUMN_STATE_BYTES: usize = 5 * 1024;
const FIXED_ALLOWANCE: usize = 512 * 1024;
const WIDE: usize = 1024 * 1024;
const JSON_NAME_LIMIT: usize = 1024 * 1024;
const SHEET_CELL: usize = 26_208;

struct Shape {
    columns_at_n: usize,
    name_bytes_at_n: usize,
    growth: usize,
    columns_grown: usize,
}

fn few_long_names() -> Shape {
    Shape {
        columns_at_n: 4,
        name_bytes_at_n: WIDE,
        growth: 8,
        columns_grown: 4,
    }
}

fn json_sized_names() -> Shape {
    Shape {
        columns_at_n: 4,
        name_bytes_at_n: JSON_NAME_LIMIT / 2,
        growth: 2,
        columns_grown: 4,
    }
}

fn sheet_sized_names() -> Shape {
    Shape {
        columns_at_n: WIDE / SHEET_CELL,
        name_bytes_at_n: WIDE,
        growth: 8,
        columns_grown: 8 * WIDE / SHEET_CELL,
    }
}

fn prepare_process() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::env::set_var("IQLEB_MEMORY_BUDGET_MB", BUDGET_MIB.to_string());
        let dir = tempfile::tempdir().unwrap();
        let input = csv_with_long_names(dir.path(), 1, 8, false);
        iqleb_core::inspect(&input, None).expect("the warm-up file reads");
    });
}

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn csv_with_long_names(dir: &Path, columns: usize, name_bytes: usize, tab: bool) -> PathBuf {
    let (separator, file) = if tab {
        ("\t", "names.tsv")
    } else {
        (",", "names.csv")
    };
    let each = name_bytes / columns;
    let header = (0..columns)
        .map(|i| format!("{i:04}{}", "x".repeat(each - 4)))
        .collect::<Vec<_>>()
        .join(separator);
    let row = vec!["1"; columns].join(separator);
    let path = dir.join(file);
    std::fs::write(&path, format!("{header}\n{row}\n")).unwrap();
    path
}

fn copies(peak: usize, columns: usize, name_bytes: usize) -> f64 {
    peak.saturating_sub(columns * COLUMN_STATE_BYTES + FIXED_ALLOWANCE) as f64 / name_bytes as f64
}

fn convert_peak(format: OutputFormat, columns: usize, name_bytes: usize) -> usize {
    prepare_process();
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_long_names(dir.path(), columns, name_bytes, format == OutputFormat::Csv);
    let options = ConvertOptions {
        to: format,
        ..Default::default()
    };
    let output = dir.path().join(format!("out.{}", format.extension()));
    let (converted, peak) = peak_of(|| iqleb_core::convert(&input, &output, &options, |_| {}));
    converted.unwrap_or_else(|e| panic!("{} {name_bytes}: {e}", format.token()));
    peak
}

fn inspect_peak(columns: usize, name_bytes: usize) -> usize {
    prepare_process();
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_long_names(dir.path(), columns, name_bytes, false);
    let (inspected, peak) = peak_of(|| iqleb_core::inspect(&input, None));
    let read = inspected.expect("inspect reads");
    assert_eq!(read.columns.len(), columns);
    peak
}

fn assert_within_charge(label: &str, shape: &Shape, peak_at: impl Fn(usize, usize) -> usize) {
    let _serial = serial();
    let sizes = [
        ("N".to_string(), shape.columns_at_n, shape.name_bytes_at_n),
        (
            format!("{}N", shape.growth),
            shape.columns_grown,
            shape.growth * shape.name_bytes_at_n,
        ),
    ];
    for (size, columns, name_bytes) in sizes {
        let measured = copies(peak_at(columns, name_bytes), columns, name_bytes);
        println!("{label}: copies per name byte at {size} {measured:.2}");
        assert!(measured >= 1.0, "{label} {size} retains {measured:.2}");
        assert!(
            measured <= NAME_COPIES as f64,
            "{label} {size} retains {measured:.2} copies, charged {NAME_COPIES}"
        );
    }
}

fn assert_writer_within_charge(format: OutputFormat, shape: Shape) {
    assert_within_charge(format.token(), &shape, |columns, bytes| {
        convert_peak(format, columns, bytes)
    });
}

#[test]
fn csv_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Csv, few_long_names());
}

#[test]
fn tsv_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Tsv, few_long_names());
}

#[test]
fn json_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Json, json_sized_names());
}

#[test]
fn jsonl_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Jsonl, json_sized_names());
}

#[test]
fn parquet_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Parquet, few_long_names());
}

#[test]
fn arrow_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Arrow, few_long_names());
}

#[test]
fn xlsx_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Xlsx, sheet_sized_names());
}

#[test]
fn ods_writer_retains_at_most_the_charged_name_copies() {
    assert_writer_within_charge(OutputFormat::Ods, sheet_sized_names());
}

#[test]
fn inspect_retains_at_most_the_charged_name_copies() {
    assert_within_charge("inspect", &few_long_names(), inspect_peak);
}

#[test]
fn inspect_of_sheet_sized_names_retains_at_most_the_charged_name_copies() {
    assert_within_charge("inspect sheet-sized", &sheet_sized_names(), inspect_peak);
}

#[test]
fn a_measurement_is_judged_before_the_next_one_starts() {
    SERIAL.clear_poison();
    let judged = std::panic::catch_unwind(|| {
        assert_within_charge("judged", &few_long_names(), |_, _| 0);
    });
    assert!(judged.is_err());
    assert!(SERIAL.is_poisoned(), "the lock was free during the verdict");
    SERIAL.clear_poison();
}

#[test]
fn a_measurement_does_not_depend_on_running_first() {
    let _serial = serial();
    let test = "jsonl_writer_retains_at_most_the_charged_name_copies";
    let alone = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&alone.stdout);
    assert!(
        alone.status.success() && text.contains("1 passed"),
        "{text}"
    );
}
