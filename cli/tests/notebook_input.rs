use crate::common::{run_on, stderr_of, write_file};
use crate::formats_plain_text::format_entry;

const NOTEBOOK: &[u8] = br##"{
 "nbformat": 4,
 "nbformat_minor": 5,
 "metadata": {"language_info": {"name": "python"}},
 "cells": [
  {"cell_type": "markdown", "metadata": {}, "source": "# Title"},
  {"cell_type": "code", "execution_count": 1, "metadata": {}, "source": "print(1)",
   "outputs": [
    {"output_type": "stream", "name": "stdout", "text": "1\n"},
    {"output_type": "display_data", "metadata": {}, "data": {"text/html": "<script>alert(1)</script>", "text/plain": "shown"}}
   ]}
 ]
}"##;

#[test]
fn notebook_converts_to_markdown_by_default_and_to_text_targets_on_request() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "analysis.ipynb", NOTEBOOK);

    let default = run_on(&["convert"], &source);
    assert!(default.status.success(), "stderr: {}", stderr_of(&default));
    let markdown = std::fs::read_to_string(directory.path().join("analysis.md")).expect("md");
    assert!(markdown.contains("# Title"), "{markdown}");
    assert!(markdown.contains("```python\nprint(1)\n```"), "{markdown}");
    assert!(stderr_of(&default).contains("active output"));

    let plain = run_on(&["convert", "--to", "plain-text", "-o", "-"], &source);
    assert!(plain.status.success(), "stderr: {}", stderr_of(&plain));
    assert!(stderr_of(&plain).contains("Jupyter notebook content"));
    let text = String::from_utf8(plain.stdout).expect("utf-8");
    assert!(text.starts_with("Title\n"), "{text}");
    assert!(!text.contains("alert"), "{text}");

    let html = run_on(&["convert", "--to", "html", "-o", "-"], &source);
    assert!(html.status.success(), "stderr: {}", stderr_of(&html));
    let page = String::from_utf8(html.stdout).expect("utf-8");
    assert!(page.contains("<title>Title</title>"), "{page}");
    assert!(!page.contains("<script"), "{page}");
}

#[test]
fn notebook_has_no_docx_route_and_an_old_format_is_refused_by_name() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "analysis.ipynb", NOTEBOOK);
    let docx = run_on(&["convert", "--to", "docx"], &source);
    assert!(!docx.status.success());
    assert!(!directory.path().join("analysis.docx").exists());

    let old = write_file(directory.path(), "old.ipynb", b"{\"nbformat\": 3}");
    let refused = run_on(&["convert", "--to", "markdown"], &old);
    assert!(!refused.status.success());
    assert!(
        stderr_of(&refused).contains("nbformat 3"),
        "{}",
        stderr_of(&refused)
    );
    assert!(!directory.path().join("old.md").exists());
}

#[test]
fn notebook_is_listed_as_a_stable_input_only_document_format() {
    let entry = format_entry("ipynb");
    assert_eq!(entry["family"], "document");
    assert_eq!(entry["inputOnly"], true);
    assert_eq!(
        entry["allowedOutputs"],
        serde_json::json!(["markdown", "plain-text", "html"])
    );
}
