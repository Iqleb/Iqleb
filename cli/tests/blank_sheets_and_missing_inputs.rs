use crate::common::{iqleb, run_in, stderr_of, stdout_of};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

fn blank_workbook(dir: &Path, name: &str, sheets: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let mut workbook = Workbook::new();
    for sheet in sheets {
        workbook.add_worksheet().set_name(*sheet).unwrap();
    }
    workbook.save(&path).unwrap();
    path
}

fn run(args: &[&str], inputs: &[&Path]) -> std::process::Output {
    iqleb().args(args).args(inputs).output().unwrap()
}

fn json_of(output: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn an_all_blank_workbook_says_its_sheets_were_blank() {
    for jobs in ["1", "4"] {
        let dir = tempfile::tempdir().unwrap();
        let book = blank_workbook(dir.path(), "blank.xlsx", &["Sheet", "B"]);
        let output = run(
            &["convert", "--sheet", "all", "--to", "csv", "--jobs", jobs],
            &[&book],
        );
        assert_eq!(output.status.code(), Some(1), "jobs {jobs}");
        assert_eq!(
            stderr_of(&output),
            format!(
                "No sheet in '{}' has data: 2 sheets skipped.\n",
                book.display()
            ),
            "jobs {jobs}"
        );
        let stdout = stdout_of(&output);
        assert_eq!(stdout.matches("skipped: empty").count(), 2, "{stdout}");
        assert!(!stdout.contains("failed"), "{stdout}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[test]
fn an_all_blank_workbook_keeps_its_json_counts_and_says_blank_on_stderr() {
    for jobs in ["1", "4"] {
        let dir = tempfile::tempdir().unwrap();
        let book = blank_workbook(dir.path(), "blank.xlsx", &["Sheet", "B", "C"]);
        let output = run(
            &[
                "convert", "--sheet", "all", "--to", "csv", "--json", "--jobs", jobs,
            ],
            &[&book],
        );
        assert_eq!(output.status.code(), Some(1), "jobs {jobs}");
        let summary = json_of(&output);
        assert_eq!(summary["total"], 3);
        assert_eq!(summary["converted"], 0);
        assert_eq!(summary["skipped"], 3);
        assert_eq!(summary["failed"], 0);
        assert_eq!(
            stderr_of(&output),
            format!(
                "No sheet in '{}' has data: 3 sheets skipped.\n",
                book.display()
            ),
            "jobs {jobs}"
        );
    }
}

#[test]
fn several_all_blank_workbooks_are_counted_together() {
    let dir = tempfile::tempdir().unwrap();
    let first = blank_workbook(dir.path(), "one.xlsx", &["A", "B"]);
    let second = blank_workbook(dir.path(), "two.xlsx", &["A"]);
    let output = run(
        &["convert", "--sheet", "all", "--to", "csv"],
        &[&first, &second],
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr_of(&output),
        "No sheet in any of the 2 inputs has data: 3 sheets skipped.\n"
    );
}

#[test]
fn a_blank_sheet_beside_a_failure_still_counts_the_failure() {
    let dir = tempfile::tempdir().unwrap();
    let book = blank_workbook(dir.path(), "blank.xlsx", &["A", "B"]);
    let broken = dir.path().join("broken.xlsx");
    std::fs::write(&broken, "not a workbook").unwrap();
    let output = run(
        &["convert", "--sheet", "all", "--to", "csv"],
        &[&book, &broken],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("1 of 3 conversions failed."));
}

#[test]
fn a_missing_input_in_a_missing_directory_names_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("nodir/x.csv", "parquet"),
        ("~/data.csv", "jsonl"),
        ("nodir/x.xlsx", "csv"),
        ("nodir/x.md", "docx"),
        ("nodir/x.md", "plain-text"),
        ("nodir/x.docx", "plain-text"),
        ("nodir/x.docx", "markdown"),
        ("nodir/x.pdf", "docx"),
        ("nodir/x.png", "pdf"),
    ];
    for (name, to) in cases {
        let output = run_in(dir.path(), &["convert", name, "--to", to]);
        assert_eq!(output.status.code(), Some(1), "{name} {to}");
        let stderr = stderr_of(&output);
        let not_found = std::fs::metadata(dir.path().join(name)).unwrap_err();
        assert!(
            stderr.starts_with(&format!("Could not read '{name}': {not_found}")),
            "{name} {to}: {stderr}"
        );
        assert!(
            !stderr.contains("Failed while writing"),
            "{name} {to}: {stderr}"
        );
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_missing_input_in_a_missing_directory_has_the_json_kind_of_a_missing_input() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_in(dir.path(), &["convert", "nodir/x.csv", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let entry = &json_of(&output)["results"][0];
    assert_eq!(entry["status"], "failed");
    assert_eq!(entry["errorKind"], "io");
    assert_eq!(entry["errorFields"]["path"], "nodir/x.csv");
}

#[test]
fn a_missing_input_and_a_missing_output_directory_report_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("gone/in.csv");
    let target = dir.path().join("also-gone/out.json");
    let output = run(&["convert", "-o", target.to_str().unwrap()], &[&missing]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert!(
        stderr.starts_with(&format!("Could not read '{}'", missing.display())),
        "{stderr}"
    );
    assert!(!stderr.contains("Failed while writing"), "{stderr}");
}

#[test]
fn an_existing_input_keeps_the_output_directory_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "a\n1\n").unwrap();
    let target = dir.path().join("gone/out.json");
    let output = run(&["convert", "-o", target.to_str().unwrap()], &[&input]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert!(stderr.starts_with("Failed while writing"), "{stderr}");
    assert!(
        stderr.contains("Choose another output directory"),
        "{stderr}"
    );
}
