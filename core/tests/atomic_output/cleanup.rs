use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{convert, ConvertOptions, OutputFormat};

fn tsv_with_unrecoverable_late_error() -> String {
    let mut content = String::from("n\n");
    for i in 0..15_000 {
        content.push_str(&i.to_string());
        content.push('\n');
    }
    content.push_str("42\t99\n");
    content
}

const ALL_OUTPUTS: [OutputFormat; 5] = [
    OutputFormat::Parquet,
    OutputFormat::Csv,
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Xlsx,
];

#[test]
fn failed_conversion_leaves_no_file_at_the_output_path() {
    for to in ALL_OUTPUTS {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "data.tsv", tsv_with_unrecoverable_late_error());
        let output = dir.path().join(format!("data.{}", to.extension()));
        let options = ConvertOptions {
            to,
            ..Default::default()
        };

        let result = convert(&input, &output, &options, |_| {});
        assert!(result.is_err(), "{to}: unrecoverable late error must fail");
        assert!(
            !output.exists(),
            "{to}: failed conversion left a file at the output path"
        );
        assert_eq!(
            entries(dir.path()),
            vec!["data.tsv".to_string()],
            "{to}: failed conversion left debris in the directory"
        );
    }
}

#[test]
fn successful_conversion_leaves_exactly_the_output_and_no_temp_files() {
    for to in ALL_OUTPUTS {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "data.tsv", "a\tb\n1\tx\n2\ty\n");
        let output = dir.path().join(format!("data.{}", to.extension()));
        let options = ConvertOptions {
            to,
            ..Default::default()
        };

        let report = convert(&input, &output, &options, |_| {}).expect("conversion succeeds");
        assert_eq!(report.rows, 2);
        assert!(output.exists(), "{to}: output file missing");
        let mut expected = vec!["data.tsv".to_string(), format!("data.{}", to.extension())];
        expected.sort();
        assert_eq!(
            entries(dir.path()),
            expected,
            "{to}: unexpected directory contents after success"
        );
    }
}

#[test]
fn a_staging_file_is_reclaimed_only_once_no_process_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("data.csv");
    let staged = iqleb_core::teardown::TempOutput::reserve(&output).unwrap();
    std::fs::write(staged.path(), "a\n1\n").unwrap();
    iqleb_core::remove_if_abandoned(staged.path());
    assert!(staged.path().is_file());
    staged.commit(&output).unwrap();
    assert_eq!(entries(dir.path()), ["data.csv".to_string()]);
    let abandoned = write_file(dir.path(), ".1f-0-2a.iqleb-tmp", "a\n1\n");
    age(&abandoned);
    iqleb_core::remove_if_abandoned(&abandoned);
    assert_eq!(entries(dir.path()), ["data.csv".to_string()]);
}

#[test]
fn failed_conversion_preserves_a_preexisting_output_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.tsv", tsv_with_unrecoverable_late_error());
    let earlier = "the good output from an earlier conversion";
    let output = write_file(dir.path(), "data.parquet", earlier);

    let result = convert(&input, &output, &ConvertOptions::default(), |_| {});
    assert!(result.is_err());
    assert_eq!(std::fs::read_to_string(&output).unwrap(), earlier);
}

#[test]
fn successful_conversion_replaces_a_preexisting_output_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.tsv", "a\tb\n1\tx\n2\ty\n");
    let output = write_file(dir.path(), "data.csv", "stale leftovers");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };

    convert(&input, &output, &options, |_| {}).expect("conversion succeeds");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "a,b\n1,x\n2,y\n");
}
