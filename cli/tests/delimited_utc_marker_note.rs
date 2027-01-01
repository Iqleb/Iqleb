use crate::common::{inspect_json, iqleb, write_file};
use crate::delimited_decimal_precision::plain;
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Output};

const UTC_FILE: &str =
    "at,local\n2024-03-15T12:34:56Z,2024-03-15 12:34:56\n2024-03-15T12:34:57+00:00,2024-03-15 12:34:57\n2024-03-15T12:34:58,2024-03-15 12:34:58\n";

const DROPPED: &str = "Dropped the UTC marker (Z or +00:00) from 2 timestamps in 'at' (2) \u{2014} the instant is kept, but the column is stored as a timestamp without a zone, so the output does not say the times are UTC.";

fn convert(input: &Path, extra: &[&str]) -> (Output, Value) {
    let output = input.with_file_name("out.parquet");
    let result = iqleb()
        .args(["convert", "--to", "parquet", "--overwrite", "--json"])
        .args(extra)
        .arg(input)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    let json = serde_json::from_slice(&result.stdout).unwrap_or(Value::Null);
    (result, json)
}

fn zone_notes(notes: &Value) -> Vec<String> {
    notes
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|note| note.contains("UTC marker"))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_utc_marker_dropped_from_a_timestamp_column_is_noted_once_per_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", UTC_FILE);
    let (result, json) = convert(&input, &[]);
    assert!(result.status.success());
    assert_eq!(zone_notes(&json["results"][0]["notes"]), [DROPPED]);
}

#[test]
fn fail_on_loss_refuses_a_dropped_utc_marker() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", UTC_FILE);
    let (result, json) = convert(&input, &["--fail-on-loss"]);
    assert!(!result.status.success());
    assert_eq!(json["results"][0]["errorKind"], "fidelity-loss");
    assert_eq!(
        json["results"][0]["errorFields"]["kinds"],
        "timestampZoneDropped"
    );
    assert!(!dir.path().join("out.parquet").exists());
}

#[test]
fn naive_timestamps_and_text_columns_add_no_utc_note() {
    let dir = tempfile::tempdir().unwrap();
    let naive = write_file(
        dir.path(),
        "naive.csv",
        "at\n2024-03-15 12:34:56\n2024-03-15\n",
    );
    let (result, json) = convert(&naive, &["--fail-on-loss"]);
    assert!(result.status.success());
    assert!(zone_notes(&json["results"][0]["notes"]).is_empty());
    let utc = write_file(dir.path(), "utc.csv", UTC_FILE);
    let (result, json) = convert(&utc, &["--all-strings", "--fail-on-loss"]);
    assert!(result.status.success());
    assert!(zone_notes(&json["results"][0]["notes"]).is_empty());
}

#[test]
fn inspect_shows_the_same_utc_note_as_convert() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", UTC_FILE);
    let json = inspect_json(&input);
    assert_eq!(zone_notes(&json["notes"]), [DROPPED]);
}

#[test]
fn a_column_widened_to_text_after_the_sample_adds_no_utc_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("at\n");
    for _ in 0..10_000 {
        text.push_str("2024-03-15T12:34:56Z\n");
    }
    text.push_str("2024-03-15T12:34:56+05:00\n");
    let input = write_file(dir.path(), "late.csv", text);
    let (result, json) = convert(&input, &[]);
    assert!(result.status.success(), "{json}");
    assert!(zone_notes(&json["results"][0]["notes"]).is_empty());
}

fn both_notes(input: &Path, parallel: &Path, output: &str) -> (Output, Value) {
    let mut cmd = plain();
    let cmd: &mut Command = if parallel.as_os_str().is_empty() {
        cmd.env("IQLEB_TEXT_PARALLEL_MIN_BYTES", "999999999")
    } else {
        cmd.env("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1")
            .env("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "65536")
            .env("IQLEB_TEXT_PARALLEL_TEST_MARKER", parallel)
    };
    let result = cmd
        .args(["convert", "--to", "jsonl", "--overwrite", "--json"])
        .arg(input)
        .arg("--output")
        .arg(input.with_file_name(output))
        .output()
        .unwrap();
    let json = serde_json::from_slice(&result.stdout).unwrap_or(Value::Null);
    (result, json)
}

#[test]
fn utc_and_decimal_counts_sum_across_batches_on_both_readers() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("at,amount\n");
    for row in 0..30_000u64 {
        let at = if row % 3 == 0 { "Z" } else { "" };
        let amount = if row % 7 == 0 {
            format!("{}.99", 99_999_999_999_990 + row)
        } else {
            format!("{row}.5")
        };
        writeln!(text, "2024-03-15T12:34:56{at},{amount}").unwrap();
    }
    let input = write_file(dir.path(), "large.csv", text);
    let marker = dir.path().join("marker");
    let expected = [
        "Dropped the UTC marker (Z or +00:00) from 10,000 timestamps in 'at' (10,000) \u{2014} the instant is kept, but the column is stored as a timestamp without a zone, so the output does not say the times are UTC.".to_string(),
        "Rounded 4,286 decimals to the nearest double-precision number in 'amount' (4,286) \u{2014} a float64 column holds only about 15 significant digits.".to_string(),
    ];
    for (parallel, output) in [
        (Path::new(""), "one.jsonl"),
        (marker.as_path(), "pool.jsonl"),
    ] {
        let (result, json) = both_notes(&input, parallel, output);
        assert!(result.status.success(), "{json}");
        let mut notes: Vec<String> = json["results"][0]["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|note| note.as_str().map(str::to_string))
            .collect();
        notes.sort();
        assert_eq!(notes, expected, "{output}");
    }
    assert!(
        marker.exists() || std::thread::available_parallelism().is_ok_and(|cpus| cpus.get() < 4)
    );
}
