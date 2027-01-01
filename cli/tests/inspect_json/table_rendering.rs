use crate::common::{inspect_json, run_on, run_on_last, stderr_of, stdout_of, write_file};
use std::path::Path;

#[test]
fn inspect_separator_rule_spans_each_column_width() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(
        dir.path(),
        "wide.csv",
        "a_very_long_column_name,b\n1234567890,x\n",
    );

    let output = run_on(&["inspect"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    let rule = stdout
        .lines()
        .find(|line| line.trim_start().starts_with("---"))
        .expect("separator rule line");
    let first_cell = rule.split_whitespace().next().expect("first rule cell");
    assert!(
        rule.trim_start()
            .starts_with(&"-".repeat("a_very_long_column_name".len())),
        "rule: {rule:?}"
    );
    assert_eq!(first_cell.len(), "a_very_long_column_name".len());
}

#[test]
fn inspect_sample_output_stays_small_for_huge_cells() {
    let dir = tempfile::tempdir().expect("tempdir");
    let huge = "ع".repeat(1 << 20);
    let input = write_file(
        dir.path(),
        "huge.csv",
        format!("id,body\n1,{huge}\n2,{huge}\n"),
    );

    let text = run_on(&["inspect"], &input);
    assert!(text.status.success(), "stderr: {}", stderr_of(&text));
    assert!(
        text.stdout.len() < 50_000,
        "text output {} bytes",
        text.stdout.len()
    );

    let value = inspect_json(&input);
    assert!(value["sample"].to_string().len() < 50_000);
    let cell = value["sample"][0][1].as_str().expect("sample cell");
    assert_eq!(cell.chars().count(), 257);
}

fn inspect_table(path: &Path) -> (String, String) {
    let output = run_on(&["inspect"], path);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    (stdout_of(&output), stderr_of(&output))
}

#[test]
fn inspect_table_keeps_each_row_on_one_line_and_shows_tab_break_and_space() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(
        dir.path(),
        "cells.csv",
        "id,code,note\n1,\" \",\"a\tb\"\n2,X,\"line one\nline two\"\n",
    );

    let (stdout, _) = inspect_table(&input);

    assert!(!stdout.contains('\t'), "stdout: {stdout:?}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.iter().filter(|l| l.starts_with("  note")).count(), 1);
    let note = lines.iter().find(|l| l.starts_with("  note ")).unwrap();
    assert!(
        note.contains("a\\tb") && note.contains("line one\\nline two"),
        "{note}"
    );
    let code = lines.iter().find(|l| l.starts_with("  code ")).unwrap();
    assert!(code.contains("\" \""), "{code}");
    assert!(lines.contains(&"  1 | \" \" | a\\tb"), "stdout: {stdout:?}");
    assert!(
        lines.contains(&"  2 | X | line one\\nline two"),
        "stdout: {stdout:?}"
    );
}

#[test]
fn inspect_table_never_writes_escape_or_carriage_return_bytes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cr = write_file(dir.path(), "cr.csv", "id,amount\n1,\"100\r999\"\n");
    let hdr = write_file(dir.path(), "hdr.csv", "id,na\u{1b}[8mme\n1,x\n");

    for input in [cr, hdr] {
        let (stdout, stderr) = inspect_table(&input);
        assert!(
            !stdout.contains('\u{1b}') && !stdout.contains('\r'),
            "{stdout:?}"
        );
        assert!(
            !stderr.contains('\u{1b}') && !stderr.contains('\r'),
            "{stderr:?}"
        );
    }
    let (stdout, _) = inspect_table(&dir.path().join("cr.csv"));
    assert!(stdout.contains("  1 | 100\\r999"), "{stdout:?}");
    let (stdout, _) = inspect_table(&dir.path().join("hdr.csv"));
    assert!(stdout.contains("na\\u{1B}[8mme"), "{stdout:?}");
}

#[test]
fn conversion_note_escapes_control_characters_in_a_column_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut csv = String::from("id,v\u{1b}[8mhidden\n");
    for row in 0..20_000 {
        csv.push_str(&format!("{row},{row}\n"));
    }
    csv.push_str("20000,text\n");
    let input = write_file(dir.path(), "late.csv", &csv);
    let output_path = dir.path().join("late.parquet");

    let output = run_on_last(
        &["convert"],
        &input,
        &["--to", "parquet", "-o"],
        &output_path,
    );

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stderr = stderr_of(&output);
    assert!(stderr.contains("note: "), "stderr: {stderr:?}");
    assert!(!stderr.contains('\u{1b}'), "stderr: {stderr:?}");
    assert!(stderr.contains("\\u{1B}[8mhidden"), "stderr: {stderr:?}");
}
