use crate::common::{run_on, stderr_of, stdout_of, write_file};

const NOTE: &str = "First line\nsecond line\n\nNext paragraph\n";

#[test]
fn a_txt_conversion_to_a_file_names_plain_text_in_the_summary_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "note.txt", NOTE);

    for target in ["docx", "markdown"] {
        let output = run_on(&["convert", "--to", target], &input);
        assert!(output.status.success(), "{}", stderr_of(&output));
        let stdout = stdout_of(&output);
        assert!(
            stdout.contains("(plain-text content; semantic/editable)"),
            "{target}: {stdout}"
        );
        assert!(!stdout.contains("Markdown content"), "{target}: {stdout}");
    }
}

#[test]
fn a_txt_conversion_to_standard_output_names_plain_text_in_the_summary_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "note.txt", NOTE);

    let output = run_on(&["convert", "--to", "markdown", "-o", "-"], &input);

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("note.txt → stdout (plain-text content; semantic/editable)"),
        "{}",
        stderr_of(&output)
    );
}
