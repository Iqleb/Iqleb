use std::path::{Path, PathBuf};
use std::sync::Once;

use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const BUDGET_MB: &str = "192";
const CHAIN_DEPTH: usize = 16;
const BATCH_ROWS: usize = 8192;
const SAMPLE_ROWS: usize = 10_000;

fn configure() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB);
        std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "2");
    });
}

fn chain() -> String {
    format!("{}{}", "[".repeat(CHAIN_DEPTH), "]".repeat(CHAIN_DEPTH))
}

fn record(chains: usize, extra: &str) -> String {
    format!("{{\"a\":[{}]{extra}}}", vec![chain(); chains].join(","))
}

fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

fn records(rows: usize, chains: usize, extra: &str) -> Vec<String> {
    vec![record(chains, extra); rows]
}

fn json(rows: &[String]) -> String {
    format!("[{}]", rows.join(","))
}

fn jsonl(rows: &[String]) -> String {
    format!("{}\n", rows.join("\n"))
}

fn convert_csv(path: &Path) -> Result<(), iqleb_core::IqlebError> {
    configure();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(path, &path.with_extension("out.csv"), &options, |_| {}).map(|_| ())
}

fn inspected(path: &Path) -> Result<(), iqleb_core::IqlebError> {
    configure();
    inspect(path, None).map(|_| ())
}

#[test]
fn the_charge_of_one_batch_is_released_before_the_next_batch_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let rows = records(3 * BATCH_ROWS, 4, "");
    let path = write(dir.path(), "batches.json", &json(&rows));
    convert_csv(&path).unwrap();
}

#[test]
fn a_record_that_alone_exceeds_the_cap_is_refused_whatever_was_released() {
    let dir = tempfile::tempdir().unwrap();
    let rows = records(1, 80_000, "");
    let path = write(dir.path(), "single.json", &json(&rows));
    let error = convert_csv(&path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
}

#[test]
fn the_charge_of_a_record_read_while_discovering_the_schema_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let rows = records(3 * BATCH_ROWS, 4, ",\"n\":1e400");
    let path = write(dir.path(), "overflow.json", &json(&rows));
    convert_csv(&path).unwrap();
}

#[test]
fn the_charge_of_the_sampled_records_is_released_once_they_are_built() {
    let dir = tempfile::tempdir().unwrap();
    let rows = records(SAMPLE_ROWS + BATCH_ROWS, 5, "");
    let path = write(dir.path(), "sampled.json", &json(&rows));
    inspected(&path).unwrap();
}

#[test]
fn the_charge_of_one_json_lines_batch_is_released_before_the_next_batch() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = records(3 * BATCH_ROWS, 4, "");
    rows.insert(0, "{\"a\":5}".to_string());
    let path = write(dir.path(), "batches.jsonl", &jsonl(&rows));
    convert_csv(&path).unwrap();
}

#[test]
fn the_charge_of_a_json_lines_record_read_while_discovering_the_schema_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let rows = records(3 * BATCH_ROWS, 4, ",\"n\":1e400");
    let path = write(dir.path(), "overflow.jsonl", &jsonl(&rows));
    convert_csv(&path).unwrap();
}

#[test]
fn the_charge_of_each_sampled_json_lines_record_is_released_after_it_is_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let rows = records(SAMPLE_ROWS, 9, "");
    let path = write(dir.path(), "sampled.jsonl", &jsonl(&rows));
    inspected(&path).unwrap();
}

#[test]
fn a_json_lines_file_read_in_ranges_releases_each_batch() {
    let dir = tempfile::tempdir().unwrap();
    let padding = format!(",\"p\":\"{}\"", "x".repeat(420));
    let mut rows = records(30_000, 4, &padding);
    rows.insert(0, "{\"a\":5,\"p\":\"x\"}".to_string());
    let path = write(dir.path(), "ranges.jsonl", &jsonl(&rows));
    convert_csv(&path).unwrap();
}

#[test]
fn rows_that_together_exceed_the_cap_are_refused_although_each_fits() {
    let dir = tempfile::tempdir().unwrap();
    let rows = records(BATCH_ROWS, 10, "");
    let path = write(dir.path(), "together.json", &json(&rows));
    let error = convert_csv(&path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
}

#[test]
fn json_lines_rows_that_together_exceed_the_cap_are_refused_although_each_fits() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = records(BATCH_ROWS, 10, "");
    rows.insert(0, "{\"a\":5}".to_string());
    let path = write(dir.path(), "together.jsonl", &jsonl(&rows));
    let error = convert_csv(&path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
}

#[test]
fn a_long_list_of_empty_objects_converts_under_a_small_cap() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "empties.json",
        &format!("[{{\"a\":[{}]}}]", vec!["{}"; 2_000_000].join(",")),
    );
    convert_csv(&path).unwrap();
    inspected(&path).unwrap();
}

#[test]
fn nested_values_dropped_into_a_text_column_are_not_held_for_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = records(BATCH_ROWS, 10, "");
    rows.insert(0, "{\"a\":5}".to_string());
    let path = write(dir.path(), "text.json", &json(&rows));
    convert_csv(&path).unwrap();
}

#[test]
fn an_empty_array_is_refused_by_inspect_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "empty.json", "[]");
    let error = inspected(&path).unwrap_err();
    assert_eq!(error.kind(), "empty-input", "{error}");
    assert!(
        error.to_string().contains("the array has no records"),
        "{error}"
    );
}

#[test]
fn a_number_beyond_the_integer_range_keeps_its_digits_beside_an_out_of_range_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "digits.json",
        r#"[{"a":18446744073709551615,"b":1e400}]"#,
    );
    convert_csv(&path).unwrap();
    let csv = std::fs::read_to_string(path.with_extension("out.csv")).unwrap();
    assert!(csv.contains("18446744073709551615"), "{csv}");
}

const KEPT_LISTS: usize = 480_000;

fn kept_record() -> String {
    format!("{{\"n\":[{}]}}", vec!["[1]"; KEPT_LISTS].join(","))
}

fn dropped_record() -> String {
    "{\"t\":[[1]]}".to_string()
}

fn kept_then_dropped(extra_kept: usize) -> String {
    let mut rows = vec![kept_record(), dropped_record()];
    rows.extend(vec![kept_record(); extra_kept]);
    rows.push("{\"t\":\"x\"}".to_string());
    json(&rows)
}

#[test]
fn a_record_that_is_not_kept_gives_back_only_its_own_charge() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "dropped.json", &kept_then_dropped(0));
    convert_csv(&path).unwrap();
}

#[test]
fn the_charges_of_kept_records_stay_held_after_an_unkept_record_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "kept.json", &kept_then_dropped(1));
    let error = convert_csv(&path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
}
