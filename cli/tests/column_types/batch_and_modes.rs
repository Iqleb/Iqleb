use super::support::*;
use crate::common::{run_on, run_on_two, stderr_of, stdout_of, write_file};

#[test]
fn unknown_column_refuses_only_that_file_of_a_batch() {
    let dir = tempfile::tempdir().unwrap();
    let good = write_file(dir.path(), "good.csv", LEADING_ZEROS);
    let other = write_file(dir.path(), "other.csv", "name,qty\nx,1\n");
    let output = run_on_two(&["convert", "--column-type", "id=text"], &good, &other);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("names 'id', which is not a column"),
        "{}",
        stderr_of(&output)
    );
    assert!(dir.path().join("good.parquet").exists());
    assert!(!dir.path().join("other.parquet").exists());
}

#[test]
fn output_dir_batch_applies_the_mapping_to_every_delimited_input() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_file(dir.path(), "a.csv", LEADING_ZEROS);
    let second = write_file(dir.path(), "b.tsv", "id\tqty\n007\t1\n");
    let out = dir.path().join("out");
    let output = run(&[
        "convert",
        "--output-dir",
        out.to_str().unwrap(),
        "--column-type",
        "id=text",
        first.to_str().unwrap(),
        second.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(arrow_types(&out.join("a.parquet")), ["Utf8", "Int64"]);
    assert_eq!(arrow_types(&out.join("b.parquet")), ["Utf8", "Int64"]);
}

#[test]
fn dry_run_validates_but_never_reads_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", LEADING_ZEROS);
    let output = run_on(
        &["convert", "--dry-run", "--column-type", "missing=text"],
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(!dir.path().join("data.parquet").exists());
    let json = write_file(dir.path(), "data.json", "[{\"id\":1}]");
    let refused = run_on(&["convert", "--dry-run", "--column-type", "id=text"], &json);
    assert_eq!(refused.status.code(), Some(1));
}

#[test]
fn verify_and_list_sheets_work_with_mappings() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", INVALID_VALUE);
    let verified = run_on(
        &["convert", "--verify", "--column-type", "qty=int64"],
        &input,
    );
    assert!(verified.status.success(), "{}", stderr_of(&verified));
    assert!(stdout_of(&verified).contains("verified"));
    let listed = run_on(
        &["inspect", "--list-sheets", "--column-type", "id=text"],
        &input,
    );
    assert_eq!(listed.status.code(), Some(2));
}

#[test]
fn batch_json_reports_declarations_per_file() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_file(dir.path(), "a.csv", INVALID_VALUE);
    let second = write_file(dir.path(), "b.csv", LEADING_ZEROS);
    let output = run_on_two(
        &["convert", "--json", "--column-type", "qty=int64"],
        &first,
        &second,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    assert_eq!(
        report["results"][0]["columnTypes"]["fallbacks"][0]["columns"][0],
        "qty"
    );
    assert_eq!(
        report["results"][1]["columnTypes"]["fallbacks"],
        serde_json::json!([])
    );
    assert_eq!(
        report["results"][1]["columnTypes"]["requested"][0]["type"],
        "int64"
    );
}
