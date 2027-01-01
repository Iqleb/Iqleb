use crate::common::{convert_in as run, iqleb, stderr_of, stdout_of, write_file};
use std::process::Output;

const TABLE: &str = "id,city\n1,Paris\n2,Aleppo\n3,Paris\n";

pub(crate) fn assert_message(output: &Output, code: i32, part: &str) {
    let message = stderr_of(output);
    assert_eq!(output.status.code(), Some(code), "{message}");
    assert!(message.contains(part), "{message}");
}

#[test]
fn each_value_is_read_back_from_its_sheet() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", TABLE);
    let output = run(
        dir.path(),
        &["in.csv", "--to", "xlsx", "--split-by", "city", "--json"],
    );
    let summary: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    assert_eq!(
        summary["results"][0]["sheets"],
        serde_json::json!([{"name": "Paris", "rows": 2}, {"name": "Aleppo", "rows": 1}])
    );
    for (sheet, rows) in [
        ("Paris", "id,city\n1,Paris\n3,Paris\n"),
        ("Aleppo", "id,city\n2,Aleppo\n"),
    ] {
        let args = ["in.xlsx", "--sheet", sheet, "--to", "csv", "-o", "-"];
        assert_eq!(stdout_of(&run(dir.path(), &args)), rows);
    }
}

#[test]
fn a_missing_column_fails_its_input_only() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", TABLE);
    write_file(dir.path(), "b.csv", "id,City\n1,x\n");
    let output = run(
        dir.path(),
        &["a.csv", "b.csv", "--to", "xlsx", "--split-by", "city"],
    );
    assert_message(&output, 1, "Did you mean 'City'?");
    assert!(dir.path().join("a.xlsx").exists());
    assert!(!dir.path().join("b.xlsx").exists());
}

#[test]
fn standard_input_is_split_by_value() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", TABLE);
    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "-", "--from", "csv", "-o", "out.xlsx"])
        .args(["--split-by", "1"])
        .stdin(std::fs::File::open(input).unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    let args = ["out.xlsx", "--sheet", "Aleppo", "--to", "csv", "-o", "-"];
    assert_eq!(stdout_of(&run(dir.path(), &args)), "id,city\n2,Aleppo\n");
}

#[test]
fn the_two_splits_are_refused_together() {
    let dir = tempfile::tempdir().unwrap();
    for other in ["--split-rows", "--split-rows=5", "--combine"] {
        let output = run(
            dir.path(),
            &["x.csv", "--to", "xlsx", "--split-by", "city", other],
        );
        assert_message(&output, 2, "cannot be used with");
    }
}

#[test]
fn other_targets_and_all_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", TABLE);
    let ods = run(dir.path(), &["in.csv", "--to", "ods", "--split-by", "city"]);
    assert_message(&ods, 1, "--split-by only applies to Excel output");
    write_file(dir.path(), "in.xlsx", "");
    let all = [
        "in.xlsx",
        "--to",
        "xlsx",
        "--sheet",
        "all",
        "--split-by",
        "a",
    ];
    let all = run(dir.path(), &all);
    assert_message(&all, 1, "--split-by can't be combined with 'all'");
    write_file(dir.path(), "in.pdf", "%PDF-1.4");
    let pdf = run(dir.path(), &["in.pdf", "--to", "xlsx", "--split-by", "a"]);
    assert_message(&pdf, 1, "--split-by does not apply to a PDF");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
}
