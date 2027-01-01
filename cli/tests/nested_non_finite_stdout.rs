use crate::common::{run_in, stderr_of, stdout_of};
use std::path::Path;
use std::process::Output;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/nested-non-finite/nested.parquet"
);

const NOTE: &str = "inside nested values";

fn run(dir: &Path, output: &str) -> Output {
    run_in(dir, &["convert", FIXTURE, "--to", "csv", "-o", output])
}

#[test]
fn standard_output_carries_the_bytes_and_standard_error_the_note() {
    let dir = tempfile::tempdir().unwrap();

    let streamed = run(dir.path(), "-");
    let written = run(dir.path(), "out.csv");

    assert!(streamed.status.success(), "{}", stderr_of(&streamed));
    assert!(written.status.success(), "{}", stderr_of(&written));
    let bytes = std::fs::read(dir.path().join("out.csv")).unwrap();
    assert_eq!(streamed.stdout, bytes);
    assert!(!stdout_of(&streamed).contains(NOTE));
    let note = stderr_of(&streamed);
    assert!(
        note.contains("Wrote 3 NaN or infinite floats inside nested values"),
        "{note}"
    );
    assert!(note.contains("'lst' (2), 'st' (1)"), "{note}");
}
