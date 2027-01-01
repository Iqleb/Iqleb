use crate::common::options::options_for;
use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{ConvertOptions, OutputFormat, Progress};

const BATCH_SIZE: usize = 8192;

fn write_lines(path: &Path, header: Option<&str>, lines: impl Iterator<Item = String>) {
    let file = std::fs::File::create(path).expect("create test input");
    let mut writer = std::io::BufWriter::new(file);
    if let Some(header) = header {
        writeln!(writer, "{header}").unwrap();
    }
    for line in lines {
        writeln!(writer, "{line}").unwrap();
    }
    writer.flush().unwrap();
}

fn csv_with_rows(dir: &Path, rows: usize) -> PathBuf {
    let path = dir.join(format!("rows-{rows}.csv"));
    write_lines(
        &path,
        Some("id,name"),
        (0..rows).map(|i| format!("{i},user_{i}")),
    );
    path
}

#[test]
fn small_streaming_files_keep_an_exact_row_count() {
    let dir = tempfile::tempdir().unwrap();

    let csv = csv_with_rows(dir.path(), 12);
    let info = iqleb_core::inspect(&csv, None).unwrap();
    assert_eq!(info.row_count, Some(12));
    assert_eq!(info.sample.len(), 10);

    let jsonl = dir.path().join("small.jsonl");
    write_lines(
        &jsonl,
        None,
        (0..7).map(|i| format!("{{\"id\": {i}, \"name\": \"user_{i}\"}}")),
    );
    let info = iqleb_core::inspect(&jsonl, None).unwrap();
    assert_eq!(info.row_count, Some(7));
    assert_eq!(info.sample.len(), 7);
}

#[test]
fn large_streaming_files_report_no_row_count() {
    let dir = tempfile::tempdir().unwrap();

    let csv = csv_with_rows(dir.path(), BATCH_SIZE * 2 + 100);
    let info = iqleb_core::inspect(&csv, None).unwrap();
    assert_eq!(info.row_count, None);
    assert_eq!(info.sample.len(), 10);

    let jsonl = dir.path().join("large.jsonl");
    write_lines(
        &jsonl,
        None,
        (0..BATCH_SIZE * 2 + 100).map(|i| format!("{{\"id\": {i}}}")),
    );
    let info = iqleb_core::inspect(&jsonl, None).unwrap();
    assert_eq!(info.row_count, None);
    assert_eq!(info.sample.len(), 10);
}

#[test]
fn inspect_does_not_read_past_its_sampled_batches() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("poisoned-tail.csv");
    let rows = BATCH_SIZE * 2 + 100;
    write_lines(
        &input,
        Some("id,name"),
        (0..rows).map(|i| {
            if i == rows - 1 {
                "not-a-number,tail".to_string()
            } else {
                format!("{i},user_{i}")
            }
        }),
    );

    let info = iqleb_core::inspect(&input, None).expect("inspect stops before the poisoned row");
    assert_eq!(info.row_count, None);
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");

    let output = dir.path().join("poisoned-tail.parquet");
    let report = iqleb_core::convert(&input, &output, &ConvertOptions::default(), |_| {})
        .expect("conversion recovers from the poisoned row past inspect's sample");
    assert_eq!(report.rows, rows as u64);
    assert!(
        report.notes.iter().any(|n| n.contains("'id'")),
        "recovery note names the widened column: {:?}",
        report.notes
    );
}

#[test]
fn jsonl_conversion_progress_is_byte_based_and_completes() {
    let dir = tempfile::tempdir().unwrap();
    check_jsonl_progress(dir.path(), "flat", |i| {
        format!(r#"{{"id": {i}, "name": "user_{i}"}}"#)
    });
    check_jsonl_progress(dir.path(), "nested", |i| {
        format!(r#"{{"id": {i}, "meta": {{"tag": {i}}}}}"#)
    });
}

fn check_jsonl_progress(dir: &Path, name: &str, line: impl Fn(usize) -> String) {
    let input = dir.join(format!("{name}.jsonl"));
    write_lines(&input, None, (0..30_000).map(line));
    let input_size = std::fs::metadata(&input).unwrap().len();

    let output = dir.join(format!("{name}.parquet"));
    let mut fractions: Vec<f64> = Vec::new();
    let mut last: Option<Progress> = None;
    iqleb_core::convert(&input, &output, &ConvertOptions::default(), |p| {
        fractions.push(p.fraction().expect("streaming input has a fraction"));
        last = Some(p);
    })
    .expect("conversion succeeds");

    assert!(
        fractions.windows(2).all(|w| w[0] <= w[1]),
        "{name}: progress fractions must not go backwards: {fractions:?}"
    );
    let last = last.expect("progress reported at least once");
    assert_eq!(last.rows, 30_000, "{name}: final row count");
    assert_eq!(
        last.bytes_read,
        Some(input_size * 2),
        "{name}: a JSONL conversion reads its input twice — discovery then decode — and says so"
    );
    assert_eq!(
        last.total_bytes,
        input_size * 2,
        "{name}: total covers both"
    );
    assert_eq!(last.fraction(), Some(1.0), "{name}: progress ends at 100%");
}

#[test]
fn parquet_conversion_progress_is_byte_based_and_completes() {
    let dir = tempfile::tempdir().unwrap();

    let csv = dir.path().join("progress-source.csv");
    write_lines(
        &csv,
        Some("id,name"),
        (0..40_000).map(|i| format!("{i},user_{i}")),
    );
    let parquet = dir.path().join("progress.parquet");
    let build_options = ConvertOptions {
        to: OutputFormat::Parquet,
        row_group_size: 2_000,
        ..Default::default()
    };
    iqleb_core::convert(&csv, &parquet, &build_options, |_| {}).expect("fixture builds");
    let input_size = std::fs::metadata(&parquet).unwrap().len();

    let output = dir.path().join("progress.jsonl");
    let read_options = options_for(OutputFormat::Jsonl);
    let mut fractions: Vec<f64> = Vec::new();
    let mut last: Option<Progress> = None;
    iqleb_core::convert(&parquet, &output, &read_options, |p| {
        fractions.push(p.fraction().expect("parquet input has a fraction"));
        last = Some(p);
    })
    .expect("conversion succeeds");

    assert!(
        fractions.windows(2).all(|w| w[0] <= w[1]),
        "progress fractions must not go backwards: {fractions:?}"
    );
    let last = last.expect("progress reported at least once");
    assert_eq!(last.rows, 40_000, "final row count");
    assert_eq!(
        last.bytes_read,
        Some(input_size),
        "every input byte is accounted for"
    );
    assert_eq!(last.fraction(), Some(1.0), "progress ends at 100%");
}
