use crate::common::{run_on, stderr_of, stdout_of, write_file};

const RTF: &[u8] = br"{\rtf1\ansi {\b Plain heading}\par hello from rich text\par}";

#[test]
fn rtf_markdown_to_stdout_names_rtf_content() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "note.rtf", RTF);

    let output = run_on(&["convert", "--to", "markdown", "-o", "-"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("→ stdout (RTF content"),
        "stderr: {}",
        stderr_of(&output)
    );
    let text = String::from_utf8(output.stdout).expect("utf-8");
    assert!(text.contains("hello from rich text"), "{text}");
}

#[test]
fn rtf_inspection_names_the_rtf_mode() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "note.rtf", RTF);

    let output = run_on(&["inspect"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let text = stdout_of(&output);
    assert!(text.contains("mode:    semantic RTF inspection"), "{text}");
    assert!(!text.contains("DOCX inspection"), "{text}");
}
