#![cfg(target_os = "linux")]

use crate::address_space_budget::{iqleb_under, json_rows, rows_csv};
use crate::common::{run_on, stderr_of, write_file};
use std::path::{Path, PathBuf};

const LIMIT_KILOBYTES: u64 = 524_288;

fn pair(dir: &Path, extension: &str, bytes: &[u8]) -> Vec<PathBuf> {
    ["a", "b"]
        .map(|stem| write_file(dir, &format!("{stem}.{extension}"), bytes))
        .to_vec()
}

fn convert_batch(inputs: &[PathBuf], kilobytes: Option<u64>, jobs: Option<&str>) -> Vec<Vec<u8>> {
    let out = tempfile::tempdir().unwrap();
    let mut command = iqleb_under(kilobytes);
    command
        .args(["convert", "--to", "csv", "--output-dir"])
        .arg(out.path());
    if let Some(jobs) = jobs {
        command.args(["--jobs", jobs]);
    }
    let output = command.args(inputs).output().unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    inputs
        .iter()
        .map(|input| {
            std::fs::read(
                out.path()
                    .join(input.with_extension("csv").file_name().unwrap()),
            )
            .unwrap()
        })
        .collect()
}

fn assert_batch_matches_everywhere(inputs: &[PathBuf]) {
    let reference = convert_batch(inputs, None, None);
    assert_eq!(reference, convert_batch(inputs, None, Some("1")));
    assert_eq!(
        reference,
        convert_batch(inputs, Some(LIMIT_KILOBYTES), Some("1"))
    );
    assert_eq!(
        reference,
        convert_batch(inputs, Some(LIMIT_KILOBYTES), None)
    );
}

#[test]
fn a_parquet_batch_converts_under_512_mib_with_default_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "seed.csv", rows_csv());
    let made = run_on(&["convert", "--to", "parquet"], &csv);
    assert!(made.status.success(), "{}", stderr_of(&made));
    let parquet = std::fs::read(dir.path().join("seed.parquet")).unwrap();
    assert_batch_matches_everywhere(&pair(dir.path(), "parquet", &parquet));
}

#[test]
fn a_json_batch_converts_under_512_mib_with_default_jobs() {
    let dir = tempfile::tempdir().unwrap();
    assert_batch_matches_everywhere(&pair(dir.path(), "json", json_rows().as_bytes()));
}

#[test]
fn an_orc_batch_converts_under_512_mib_with_default_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let orc = include_bytes!("../../core/tests/fixtures/orc-invalid-text/char.orc");
    assert_batch_matches_everywhere(&pair(dir.path(), "orc", orc));
}
