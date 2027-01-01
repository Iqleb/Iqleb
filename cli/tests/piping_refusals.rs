use crate::common::{stderr_of, write_file};
use crate::piping_support::{assert_refused_before_stdin, refusal_without_reading_stdin};

#[test]
fn a_parquet_default_target_is_refused_before_stdin_is_read() {
    assert_refused_before_stdin(
        &["convert", "-", "--from", "csv"],
        &[],
        "needs a seekable file",
    );
}

#[test]
fn the_streamability_refusal_is_not_hidden_by_the_staging_limit() {
    assert_refused_before_stdin(
        &["convert", "-", "--from", "csv"],
        &[("IQLEB_STDIN_STAGE_MAX_BYTES", "8")],
        "needs a seekable file",
    );
}

#[test]
fn verify_with_stdout_is_refused_before_stdin_is_read() {
    assert_refused_before_stdin(
        &["convert", "-", "--from", "csv", "--to", "jsonl", "--verify"],
        &[],
        "--verify can't be used when writing to stdout",
    );
}

#[test]
fn a_target_in_another_format_family_is_refused_before_stdin_is_read() {
    assert_refused_before_stdin(
        &[
            "convert", "-", "--from", "csv", "--to", "png", "-o", "x.png",
        ],
        &[],
        "isn't supported",
    );
}

#[test]
fn conflicting_output_compression_is_refused_before_stdin_is_read() {
    assert_refused_before_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "-o",
            "out.jsonl.gz",
            "--output-compression",
            "zstd",
        ],
        &[],
        "conflicts with compressed destination",
    );
}

#[test]
fn skip_existing_is_decided_before_stdin_is_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let existing = write_file(dir.path(), "out.jsonl", "kept\n");
    let out = refusal_without_reading_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--to",
            "jsonl",
            "-o",
            existing.to_str().unwrap(),
            "--skip-existing",
        ],
        &[],
    );
    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "kept\n");
}
