#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iqleb_core::{ConvertOptions, OutputFormat};

static SERIAL: Mutex<()> = Mutex::new(());
#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const BUDGET_MIB: usize = 200;
const NAME_COPIES: usize = 9;
const REFUSAL_PEAK_BOUND: usize = 32 * 1024 * 1024;
const N: usize = 1024 * 1024;
const FIXED_PEAK: usize = 4 * 1024 * 1024;
const PEAK_PER_NAME_BYTE: usize = 16;

fn with_small_budget() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| std::env::set_var("IQLEB_MEMORY_BUDGET_MB", BUDGET_MIB.to_string()));
}

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn csv_with_long_names(dir: &Path, name: &str, columns: usize, name_bytes: usize) -> PathBuf {
    let each = name_bytes / columns;
    let header = (0..columns)
        .map(|i| format!("{i}{}", "x".repeat(each - 1)))
        .collect::<Vec<_>>()
        .join(",");
    let row = vec!["1"; columns].join(",");
    let path = dir.join(name);
    std::fs::write(&path, format!("{header}\n{row}\n")).unwrap();
    path
}

fn convert_peak(input: &Path, dir: &Path) -> (Result<(), iqleb_core::IqlebError>, usize) {
    let options = ConvertOptions {
        to: OutputFormat::Arrow,
        ..Default::default()
    };
    let output = dir.join("out.arrow");
    let (converted, peak) = peak_of(|| iqleb_core::convert(input, &output, &options, |_| {}));
    (converted.map(|_| ()), peak)
}

fn assert_refused_within_bound(columns: usize, name_bytes: usize, name: &str) {
    let _serial = serial();
    with_small_budget();
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_long_names(dir.path(), name, columns, name_bytes);
    let (inspected, inspect_peak) = peak_of(|| iqleb_core::inspect(&input, None));
    let error = inspected.expect_err("inspect refuses");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(inspect_peak < REFUSAL_PEAK_BOUND, "inspect {inspect_peak}");
    let (converted, peak) = convert_peak(&input, dir.path());
    let error = converted.expect_err("convert refuses");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(peak < REFUSAL_PEAK_BOUND, "convert {peak}");
}

fn assert_converts_within_bound(columns: usize, name_bytes: usize, name: &str) -> usize {
    with_small_budget();
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_long_names(dir.path(), name, columns, name_bytes);
    let (converted, peak) = convert_peak(&input, dir.path());
    converted.expect("fits the budget");
    peak
}

#[test]
fn a_few_long_names_past_the_budget_are_refused_within_the_bound() {
    let over = (BUDGET_MIB * 1024 * 1024) / NAME_COPIES + 1024;
    assert_refused_within_bound(1, over, "one.csv");
    assert_refused_within_bound(4, over, "four.csv");
}

#[test]
fn names_of_n_and_8n_bytes_convert_within_a_peak_proportional_to_their_size() {
    let _serial = serial();
    let at_n = assert_converts_within_bound(4, N, "n.csv");
    let at_8n = assert_converts_within_bound(4, 8 * N, "n8.csv");
    assert!(at_n <= FIXED_PEAK + PEAK_PER_NAME_BYTE * N, "N {at_n}");
    assert!(
        at_8n <= FIXED_PEAK + PEAK_PER_NAME_BYTE * 8 * N,
        "8N {at_8n}"
    );
    assert!(at_8n <= 8 * at_n + FIXED_PEAK, "8N {at_8n} N {at_n}");
}

#[test]
fn a_name_charged_exactly_the_memory_budget_is_read_and_one_byte_more_is_refused() {
    let _serial = serial();
    with_small_budget();
    let dir = tempfile::tempdir().unwrap();
    let at = (BUDGET_MIB * 1024 * 1024 - 5120) / NAME_COPIES;
    let input = csv_with_long_names(dir.path(), "at.csv", 1, at);
    let read = iqleb_core::inspect(&input, None).expect("charge equals the budget");
    assert_eq!(read.columns.len(), 1);
    let input = csv_with_long_names(dir.path(), "over.csv", 1, at + 1);
    let error = iqleb_core::inspect(&input, None).expect_err("one byte more");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(
        error
            .to_string()
            .contains("bytes of delimited-text column names"),
        "{error}"
    );
}
