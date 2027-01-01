use std::error::Error;
use std::path::Path;

use iqleb_core::{
    convert, convert_on_existing, convert_with_cancellation, inspect, ConversionCancellation,
    IqlebError, OnExisting, OutputFormat,
};

use super::support::{options, write_input};

fn refusal(input: &Path, to: OutputFormat) -> IqlebError {
    let output = input.with_file_name(format!("refused.{}", to.extension()));
    let error = convert(input, &output, &options(to), |_| {}).unwrap_err();
    assert!(!output.exists(), "{error:?}");
    error
}

fn assert_presentable(error: &IqlebError, kind: &str, mentions: &str) {
    let message = error.to_string();
    assert_eq!(error.kind(), kind, "{error:?}");
    assert!(IqlebError::KINDS.contains(&error.kind()));
    assert!(message.contains(mentions), "{message}");
    for trace in ["panicked", "RUST_BACKTRACE", ".rs:", "unwrap()", "Os {"] {
        assert!(!message.contains(trace), "{message}");
    }
}

#[test]
fn a_missing_file_is_an_io_error_that_keeps_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("absent.csv");

    let converted = refusal(&input, OutputFormat::Parquet);
    let inspected = inspect(&input, None).unwrap_err();

    for error in [converted, inspected] {
        assert_presentable(&error, "io", "absent.csv");
        let source = error.source().unwrap().downcast_ref::<std::io::Error>();
        assert_eq!(source.unwrap().kind(), std::io::ErrorKind::NotFound);
    }
}

#[test]
fn an_unrecognised_extension_is_an_unsupported_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "data.mystery", b"a,b\n");

    let error = refusal(&input, OutputFormat::Parquet);

    assert!(matches!(error, IqlebError::UnsupportedInputFormat(_)));
    assert_presentable(&error, "unsupported-input", "mystery");
}

#[test]
fn a_target_outside_the_route_matrix_names_both_formats() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", b"a\n1\n");

    let error = refusal(&input, OutputFormat::Flac);

    assert!(matches!(
        error,
        IqlebError::UnsupportedConversion {
            to: OutputFormat::Flac,
            ..
        }
    ));
    assert_presentable(&error, "unsupported-conversion", "isn't supported");
}

#[test]
fn an_empty_input_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "empty.csv", b"");

    let error = refusal(&input, OutputFormat::Parquet);

    assert!(matches!(error, IqlebError::EmptyInput { .. }), "{error:?}");
    assert_presentable(&error, "empty-input", "empty.csv");
}

#[test]
fn damaged_inputs_are_invalid_data_that_names_the_file() {
    let dir = tempfile::tempdir().unwrap();

    for (name, bytes, to) in [
        (
            "broken.parquet",
            &b"PAR1 not really PAR1"[..],
            OutputFormat::Csv,
        ),
        (
            "broken.json",
            &b"[{\"a\":1},{\"a\":"[..],
            OutputFormat::Parquet,
        ),
        (
            "broken.xlsx",
            &b"PK\x03\x04 cut short"[..],
            OutputFormat::Csv,
        ),
    ] {
        let input = write_input(dir.path(), name, bytes);

        let error = refusal(&input, to);

        assert!(matches!(error, IqlebError::InvalidData { .. }), "{error:?}");
        assert_presentable(&error, "invalid-data", name);
    }
}

#[test]
fn writing_onto_the_input_is_refused_and_leaves_it_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", b"a\n1\n");

    let error = convert(&input, &input, &options(OutputFormat::Tsv), |_| {}).unwrap_err();

    assert!(matches!(error, IqlebError::OutputIsInput { .. }));
    assert_presentable(&error, "output-is-input", "table.csv");
    assert_eq!(std::fs::read(&input).unwrap(), b"a\n1\n");
}

#[test]
fn preserving_an_existing_output_explains_why_nothing_was_written() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", b"a\n1\n");
    let output = write_input(dir.path(), "kept.tsv", b"old");

    let error = convert_on_existing(
        &input,
        &output,
        &options(OutputFormat::Tsv),
        OnExisting::Preserve,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap_err();

    assert_presentable(&error, "write-failed", "kept.tsv");
    assert_eq!(std::fs::read(&output).unwrap(), b"old");
}

#[test]
fn a_conversion_cancelled_before_it_starts_keeps_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "table.csv", b"a\n1\n");
    let output = write_input(dir.path(), "kept.parquet", b"old");
    let cancellation = ConversionCancellation::new();
    let shared = cancellation.clone();
    shared.cancel();

    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Parquet),
        &cancellation,
        |_| {},
    )
    .unwrap_err();

    assert!(cancellation.is_cancelled());
    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error:?}");
    assert_presentable(&error, "cancelled", "table.csv");
    assert_eq!(std::fs::read(&output).unwrap(), b"old");
}

#[test]
fn a_cancellation_from_the_progress_callback_stops_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let rows: String = (0..50_000).map(|n| format!("{n}\n")).collect();
    let input = write_input(dir.path(), "rows.csv", format!("n\n{rows}").as_bytes());
    let output = dir.path().join("rows.parquet");
    let cancellation = ConversionCancellation::new();

    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Parquet),
        &cancellation,
        |_| cancellation.cancel(),
    )
    .unwrap_err();

    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error:?}");
    assert!(!output.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
