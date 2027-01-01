use crate::common::{iqleb, run_on_last, stderr_of, write_file};
use std::path::Path;
use std::process::Output;

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";

fn convert(dir: &Path, target: &str, flags: &[&str]) -> (Output, std::path::PathBuf) {
    let input = if target == "csv" {
        write_file(dir, "data.tsv", "id\tname\n1\tAmina\n2\tOmar\n")
    } else {
        write_file(dir, "data.csv", CSV)
    };
    let out = dir.join(format!("out.{target}"));
    let output = iqleb()
        .args(["convert", "--to", target])
        .args(flags)
        .arg(&input)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("run iqleb");
    (output, out)
}

fn assert_refused(target: &str, flags: &[&str], message: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (output, out) = convert(dir.path(), target, flags);
    assert_eq!(output.status.code(), Some(1), "{target} {flags:?}");
    assert!(
        stderr_of(&output).contains(message),
        "{target} {flags:?}: {}",
        stderr_of(&output)
    );
    assert!(!out.exists(), "{target} {flags:?} wrote an output");
}

fn assert_accepted(target: &str, flags: &[&str]) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (output, out) = convert(dir.path(), target, flags);
    assert!(
        output.status.success(),
        "{target} {flags:?}: {}",
        stderr_of(&output)
    );
    assert!(out.exists());
}

#[test]
fn each_flag_is_refused_for_every_target_it_does_not_apply_to() {
    const PARQUET: &str = "Parquet output";
    const DELIMITED: &str = "CSV, TSV, PSV and delimited text output";
    let not_parquet = ["arrow", "csv", "json", "jsonl", "xlsx"];
    let not_delimited = ["parquet", "arrow", "json", "jsonl", "xlsx"];
    let cases: [(&[&str], &str, &[&str]); 5] = [
        (&["--codec", "zstd"], PARQUET, &not_parquet),
        (
            &["--codec", "zstd"],
            PARQUET,
            &["tsv", "psv", "delimited-text"],
        ),
        (&["--row-group-size", "65536"], PARQUET, &not_parquet),
        (&["--output-no-header"], DELIMITED, &not_delimited),
        (&["--line-ending", "crlf"], DELIMITED, &not_delimited),
    ];
    for (flags, applies_to, targets) in cases {
        for target in targets {
            let upper = target.to_uppercase();
            let message = format!("{} only applies to {applies_to}, not {upper}.", flags[0]);
            assert_refused(target, flags, &message);
        }
    }
    assert_refused(
        "arrow",
        &["--codec", "lz4"],
        "--codec only applies to Parquet output, not ARROW.",
    );
    assert_refused(
        "json",
        &["--output-line-ending", "lf"],
        "--line-ending only applies to CSV, TSV, PSV and delimited text output, not JSON.",
    );
}

#[test]
fn an_explicit_default_codec_is_still_refused_for_a_non_parquet_target() {
    assert_refused(
        "arrow",
        &["--codec", "snappy"],
        "--codec only applies to Parquet output, not ARROW.",
    );
}

#[test]
fn applicable_targets_still_accept_their_flags() {
    assert_accepted(
        "parquet",
        &["--codec", "zstd:3", "--row-group-size", "1024"],
    );
    assert_accepted("parquet", &["--codec", "snappy"]);
    for target in ["csv", "tsv", "psv", "delimited-text"] {
        assert_accepted(target, &["--output-no-header", "--line-ending", "crlf"]);
    }
}

#[test]
fn default_codec_and_row_group_size_are_never_refused() {
    for target in ["arrow", "csv", "json", "jsonl", "xlsx"] {
        assert_accepted(target, &[]);
    }
}

#[test]
fn a_mixed_default_target_batch_applies_each_flag_where_it_fits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let csv = write_file(dir.path(), "in.csv", CSV);
    let seed = run_on_last(
        &["convert", "--to", "parquet"],
        &csv,
        &["-o"],
        dir.path().join("p.parquet"),
    );
    assert!(seed.status.success(), "{}", stderr_of(&seed));
    let parquet = dir.path().join("p.parquet");
    let plain_dir = dir.path().join("plain");
    let flagged_dir = dir.path().join("flagged");

    let plain = iqleb()
        .args(["convert", "--output-dir"])
        .arg(&plain_dir)
        .args([&csv, &parquet])
        .output()
        .expect("run iqleb");
    assert!(plain.status.success(), "{}", stderr_of(&plain));

    let flagged = iqleb()
        .args([
            "convert",
            "--codec",
            "zstd",
            "--row-group-size",
            "2048",
            "--output-no-header",
            "--line-ending",
            "crlf",
            "--output-dir",
        ])
        .arg(&flagged_dir)
        .args([&csv, &parquet])
        .output()
        .expect("run iqleb");
    assert!(flagged.status.success(), "{}", stderr_of(&flagged));

    assert_ne!(
        std::fs::read(plain_dir.join("in.parquet")).unwrap(),
        std::fs::read(flagged_dir.join("in.parquet")).unwrap()
    );
    assert_eq!(
        std::fs::read(flagged_dir.join("p.csv")).unwrap(),
        b"1,Amina\r\n2,Omar\r\n"
    );
}
