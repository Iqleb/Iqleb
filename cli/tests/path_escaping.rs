#![cfg(unix)]

use crate::common::{
    run_between, run_on, run_on_two, run_with_stdin, stderr_of, stdout_of, write_file,
};
use rust_xlsxwriter::Workbook;
use std::path::Path;
use std::process::Output;

const NAMES: [&str; 4] = [
    "esc\u{1b}[31mred.csv",
    "nl\nFAKE: 1 of 1 converted.csv",
    "cr\rx.csv",
    "tab\tx.csv",
];
const PROSE: &str = "Dear team\nThe quarterly meeting moved to Monday\nPlease bring the reports\n";

fn assert_clean_lines(text: &str, count: usize, label: &str) {
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{label}: {text:?}"
    );
    assert_eq!(text.lines().count(), count, "{label}: {text:?}");
}

fn csv_named(dir: &Path, name: &str) -> std::path::PathBuf {
    write_file(dir, name, "a,b\n1,2\n")
}

fn convert(args: &[&str], input: &Path) -> Output {
    run_between(&["convert"], input, args)
}

#[test]
fn single_success_skip_and_verify_lines_escape_control_characters() {
    for name in NAMES {
        let dir = tempfile::tempdir().unwrap();
        let input = csv_named(dir.path(), name);
        let output = dir.path().join(format!("o-{name}.json"));
        let output_arg = output.to_str().unwrap();
        let converted = convert(&["--to", "json", "-o", output_arg], &input);
        assert!(converted.status.success(), "{}", stderr_of(&converted));
        assert_clean_lines(&stdout_of(&converted), 1, "single");
        let skipped = convert(
            &["--to", "json", "-o", output_arg, "--skip-existing"],
            &input,
        );
        assert!(skipped.status.success(), "{}", stderr_of(&skipped));
        assert_clean_lines(&stdout_of(&skipped), 1, "skip");
        let verified = convert(&["--to", "jsonl", "--verify"], &input);
        assert!(verified.status.success(), "{}", stderr_of(&verified));
        assert_clean_lines(&stdout_of(&verified), 1, "verify");
    }
}

#[test]
fn single_success_line_names_the_escaped_path() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv_named(dir.path(), "esc\u{1b}[31mred.csv");
    let converted = convert(&["--to", "jsonl"], &input);
    assert!(converted.status.success(), "{}", stderr_of(&converted));
    assert!(
        stdout_of(&converted).contains("esc\\u{1B}[31mred.csv → "),
        "{}",
        stdout_of(&converted)
    );
}

#[test]
fn batch_success_skip_and_output_dir_lines_escape_control_characters() {
    for name in NAMES {
        let dir = tempfile::tempdir().unwrap();
        let input = csv_named(dir.path(), name);
        let other = csv_named(dir.path(), "plain.csv");
        let converted = run_on_two(&["convert", "--to", "jsonl"], &input, &other);
        assert!(converted.status.success(), "{}", stderr_of(&converted));
        assert_clean_lines(&stdout_of(&converted), 3, "batch");
        let skipped = run_on_two(
            &["convert", "--to", "jsonl", "--skip-existing"],
            &input,
            &other,
        );
        assert!(skipped.status.success(), "{}", stderr_of(&skipped));
        assert_clean_lines(&stdout_of(&skipped), 3, "batch skip");
        let out_dir = dir.path().join(format!("out-{name}"));
        let directed = run_on_two(
            &[
                "convert",
                "--to",
                "json",
                "--verify",
                "--output-dir",
                out_dir.to_str().unwrap(),
            ],
            &input,
            &other,
        );
        assert!(directed.status.success(), "{}", stderr_of(&directed));
        assert_clean_lines(&stdout_of(&directed), 3, "output-dir");
    }
}

#[test]
fn sheet_skip_line_escapes_the_input_path() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book\u{1b}[31m\nFAKE.xlsx");
    let mut workbook = Workbook::new();
    let first = workbook.add_worksheet().set_name("Sheet1").unwrap();
    first.write_string(0, 0, "id").unwrap();
    first.write_number(1, 0, 1.0).unwrap();
    workbook.add_worksheet().set_name("Sheet2").unwrap();
    workbook.save(&book).unwrap();
    let output = convert(&["--sheet", "all", "--to", "csv"], &book);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_clean_lines(&stdout_of(&output), 3, "sheet skip");
}

#[test]
fn piped_lines_escape_control_characters() {
    for name in NAMES {
        let dir = tempfile::tempdir().unwrap();
        let input = csv_named(dir.path(), name);
        let to_stdout = convert(&["--to", "jsonl", "-o", "-"], &input);
        assert_clean_lines(&stderr_of(&to_stdout), 1, "file to stdout");
        let target = dir.path().join(format!("piped-{name}.jsonl"));
        let target_arg = target.to_str().unwrap();
        let args = [
            "convert", "-", "--from", "csv", "--to", "jsonl", "-o", target_arg,
        ];
        let written = run_with_stdin(&args, "a,b\n1,2\n");
        assert!(written.status.success(), "{}", stderr_of(&written));
        assert_clean_lines(&stdout_of(&written), 1, "stdin to file");
        let skipped = run_with_stdin(&[&args[..], &["--skip-existing"]].concat(), "a,b\n1,2\n");
        assert_clean_lines(&stdout_of(&skipped), 1, "stdin skip");
    }
}

#[test]
fn path_warnings_escape_control_characters() {
    let dir = tempfile::tempdir().unwrap();
    let memo = write_file(dir.path(), "memo\u{1b}[31m\nFAKE.txt", PROSE);
    let single = convert(&["--to", "jsonl", "-o", "-"], &memo);
    let other = write_file(dir.path(), "plain.txt", PROSE);
    let batch = run_on_two(&["convert", "--to", "jsonl"], &memo, &other);
    let listed = dir.path().join("listed");
    std::fs::create_dir(&listed).unwrap();
    let list = write_file(&listed, "memo\u{1b}[31m\nFAKE.txt", "id\nA100\nA101\n");
    let inspected = run_on(&["inspect"], &list);
    for (output, label) in [(single, "single"), (batch, "batch"), (inspected, "inspect")] {
        let stderr = stderr_of(&output);
        assert!(output.status.success(), "{label}: {stderr}");
        assert!(stderr.contains("warning: "), "{label}: {stderr:?}");
        assert!(
            !stderr.chars().any(|c| c.is_control() && c != '\n'),
            "{label}: {stderr:?}"
        );
        assert!(!stderr.contains("\nFAKE"), "{label}: {stderr:?}");
    }
}

#[test]
fn json_results_keep_the_exact_path() {
    let dir = tempfile::tempdir().unwrap();
    let input = csv_named(dir.path(), "esc\u{1b}[31m\nred.csv");
    let output = convert(&["--to", "jsonl", "--json"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["results"][0]["input"].as_str().unwrap(),
        input.to_str().unwrap()
    );
}
