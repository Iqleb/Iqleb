use crate::common::{run_on, run_on_two, run_with_stdin, stderr_of, stdout_of, write_file};

const SOURCE: &[u8] =
    "# تقرير\n\nمرحبا <script>alert(1)</script> [x](javascript:alert(1))\n".as_bytes();

#[test]
fn markdown_converts_to_html_with_a_default_name() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.md", SOURCE);
    let output = run_on(&["convert", "--to", "html"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let html = std::fs::read_to_string(directory.path().join("notes.html")).expect("notes.html");
    assert!(html.contains("<h1 dir=\"rtl\">تقرير</h1>"), "{html}");
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("javascript:"), "{html}");
    assert!(
        stdout_of(&output).contains("(Markdown content; semantic/readable)"),
        "stdout: {}",
        stdout_of(&output)
    );
}

#[test]
fn json_output_names_the_fidelity_and_reports_the_unsafe_links() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.md", SOURCE);
    let output = run_on(&["convert", "--to", "html", "--json"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&output)).expect("json");
    let document = &report["results"][0]["document"];
    assert_eq!(document["fidelity"], "html-semantic-readable");
    let constructs: Vec<_> = document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|diagnostic| diagnostic["construct"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        constructs.contains(&"unsafe hyperlink target".to_owned()),
        "{constructs:?}"
    );
}

#[test]
fn stdout_carries_the_same_bytes_as_the_file() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.md", SOURCE);
    let file = directory.path().join("file.html");
    let written = run_on_two(&["convert", "--to", "html", "-o"], &file, &source);
    assert!(written.status.success(), "stderr: {}", stderr_of(&written));
    let piped = run_on(&["convert", "--to", "html", "-o", "-"], &source);
    assert!(piped.status.success(), "stderr: {}", stderr_of(&piped));
    assert_eq!(std::fs::read(&file).unwrap(), piped.stdout);
}

#[test]
fn stdin_markdown_streams_html() {
    let output = run_with_stdin(
        &[
            "convert", "-", "--from", "markdown", "--to", "html", "-o", "-",
        ],
        b"# Title\n\ntext\n",
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(stdout_of(&output).contains("<h1 dir=\"ltr\">Title</h1>"));
}

#[test]
fn a_tabular_input_refuses_the_html_target() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "table.csv", b"a,b\n1,2\n");
    let output = run_on(&["convert", "--to", "html"], &source);
    assert!(!output.status.success());
    assert!(!directory.path().join("table.html").exists());
}
