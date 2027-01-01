use crate::common::{run_on, run_on_two, stderr_of, stdout_of, write_file};

const SOURCE: &str = "# عنوان التقرير\n\nParagraph with  two spaces, `رمز`, and שלום.\n\n| Key | Value |\n| --- | --- |\n| one | ١ |\n\n```rust\nlet قيمة = ١;\nlet نتيجة = قيمة;\n```\n";
const EXPECTED: &str = "عنوان التقرير\n\nParagraph with  two spaces, رمز, and שלום.\n\nKey | Value\none | ١\n\nlet قيمة = ١;\nlet نتيجة = قيمة;\n";

#[test]
fn plain_text_token_writes_deterministic_unicode_rtl_table_and_code_output() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.final.markdown", SOURCE);
    let source_before = std::fs::read(&source).expect("source before conversion");

    let first = run_on(&["convert", "--to", "plain-text"], &source);
    assert!(first.status.success(), "stderr: {}", stderr_of(&first));
    let first_path = directory.path().join("notes.final.txt");
    assert_eq!(std::fs::read_to_string(&first_path).unwrap(), EXPECTED);
    assert_eq!(std::fs::read(&source).unwrap(), source_before);
    assert!(stdout_of(&first).contains("Markdown content; flattened plain text"));
    assert!(
        stderr_of(&first).contains("[fidelity-loss] document formatting"),
        "stderr: {}",
        stderr_of(&first)
    );

    let second_path = directory.path().join("explicit.txt");
    let second = run_on_two(
        &["convert", "--to", "plain-text", "-o"],
        &second_path,
        &source,
    );
    assert!(second.status.success(), "stderr: {}", stderr_of(&second));
    assert_eq!(
        std::fs::read(&first_path).unwrap(),
        std::fs::read(&second_path).unwrap()
    );
}

#[test]
fn txt_is_not_a_document_output_alias_and_json_reports_formatting_loss() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.md", SOURCE);
    let rejected = run_on(&["convert", "--to", "txt"], &source);
    assert!(!rejected.status.success());
    assert!(
        stderr_of(&rejected).contains("plain-text"),
        "stderr: {}",
        stderr_of(&rejected)
    );
    assert!(!directory.path().join("notes.txt").exists());

    let output = directory.path().join("notes.txt");
    let json = run_on_two(
        &["convert", "--json", "--to", "plain-text", "-o"],
        &output,
        &source,
    );
    assert!(json.status.success(), "stderr: {}", stderr_of(&json));
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).expect("JSON summary");
    let document = &value["results"][0]["document"];
    assert_eq!(document["fidelity"], "plain-text-flattened");
    assert!(document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|diagnostic| diagnostic["code"] == "fidelity-loss"));
}

#[test]
fn empty_markdown_writes_an_empty_plain_text_file() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "empty.md", "");
    let output = directory.path().join("empty.txt");
    let result = run_on_two(&["convert", "--to", "plain-text", "-o"], &output, &source);
    assert!(result.status.success(), "stderr: {}", stderr_of(&result));
    assert_eq!(std::fs::read(&output).unwrap(), b"");
}

#[test]
fn plain_text_on_stdout_keeps_the_file_conversion_warnings_and_measure() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(
        directory.path(),
        "note.md",
        "# Title\n\nHello *world*.\n\n> a\n",
    );
    let output = directory.path().join("note.txt");
    let file = run_on_two(&["convert", "--to", "plain-text", "-o"], &output, &source);
    assert!(file.status.success(), "stderr: {}", stderr_of(&file));
    let warnings = stderr_of(&file);
    assert!(
        warnings.contains("warning: [unsupported-content] block quote")
            && warnings.contains("warning: [fidelity-loss] document formatting"),
        "stderr: {warnings}"
    );

    let piped = run_on(&["convert", "--to", "plain-text", "-o", "-"], &source);
    assert!(piped.status.success(), "stderr: {}", stderr_of(&piped));
    assert_eq!(piped.stdout, std::fs::read(&output).unwrap());
    assert_eq!(
        stderr_of(&piped),
        format!(
            "{warnings}{} → stdout (Markdown content; flattened plain text)\n",
            source.display()
        )
    );
}
