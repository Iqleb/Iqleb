use crate::common;

use common::{iqleb, run_on, stderr_of, stdout_of, write_file};

const DESIGN: &str = "Iqleb — Design specification\n\
    Colors, typography, and spacing.\n\
    The \"primary\" action stays prominent.\n\
    Use \"Material Design,\" then \"Material You,\" as references.\n\
    Say \"yes\" or \"no\", then continue.\n";

#[test]
fn inspect_reports_a_plain_text_document() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "DESIGN (1).txt", DESIGN);

    let output = run_on(&["inspect"], &input);

    assert!(output.status.success(), "{}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(stdout.contains("plain text document"), "{stdout}");
    assert!(stdout.contains("Design specification"), "{stdout}");
}

#[test]
fn convert_defaults_to_docx_and_accepts_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "DESIGN (1).txt", DESIGN);

    let default = run_on(&["convert"], &input);
    assert!(default.status.success(), "{}", stderr_of(&default));
    assert!(std::fs::read(dir.path().join("DESIGN (1).docx"))
        .unwrap()
        .starts_with(b"PK"));

    let markdown = run_on(&["convert", "--to", "markdown"], &input);
    assert!(markdown.status.success(), "{}", stderr_of(&markdown));
    let text = std::fs::read_to_string(dir.path().join("DESIGN (1).md")).unwrap();
    assert!(text.contains("Design specification"), "{text}");
}

#[test]
fn a_table_target_is_refused_and_an_explicit_delimiter_reads_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.txt", DESIGN);

    let refused = run_on(&["convert", "--to", "jsonl", "-o", "-"], &input);
    assert!(!refused.status.success());
    assert!(!stderr_of(&refused).contains("Csv error"));

    let forced = run_on(
        &["convert", "--to", "jsonl", "-o", "-", "--delimiter", "|"],
        &input,
    );
    assert!(forced.status.success(), "{}", stderr_of(&forced));
}

#[test]
fn a_batch_of_prose_to_a_document_target_prints_no_tabular_warning() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_file(dir.path(), "first.txt", DESIGN);
    let second = write_file(dir.path(), "second.txt", DESIGN);
    let out = dir.path().join("out");

    let output = iqleb()
        .args(["convert", "--to", "markdown", "--output-dir"])
        .arg(&out)
        .arg(&first)
        .arg(&second)
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", stderr_of(&output));
    let stderr = stderr_of(&output);
    assert!(!stderr.contains("doesn't look like tabular"), "{stderr}");
    assert!(out.join("first.md").exists() && out.join("second.md").exists());
}

#[test]
fn a_batch_of_prose_to_a_table_target_keeps_the_tabular_warning() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_file(dir.path(), "first.txt", "one\ntwo\nthree\n");
    let second = write_file(dir.path(), "second.txt", "four\nfive\n");
    let out = dir.path().join("out");

    let output = iqleb()
        .args(["convert", "--to", "csv", "--output-dir"])
        .arg(&out)
        .arg(&first)
        .arg(&second)
        .output()
        .unwrap();

    let stderr = stderr_of(&output);
    assert_eq!(
        stderr.matches("doesn't look like tabular").count(),
        2,
        "{stderr}"
    );
}

#[test]
fn standard_input_paragraphs_group_into_markdown() {
    let output = common::run_with_stdin(
        &[
            "convert", "-", "--from", "txt", "--to", "markdown", "-o", "-",
        ],
        "a\nb\n\nc\n",
    );

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(stdout_of(&output).trim_end().split("\n\n").count(), 2);
}
