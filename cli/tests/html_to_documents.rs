use crate::common;
use crate::formats_plain_text::format_entry;

use common::{iqleb, run_on, run_with_stdin, stderr_of, stdout_of, write_file};
use iqleb_core::rich_content::{read_docx, summarize_document};

const ARTICLE: &[u8] = include_bytes!("../../core/tests/fixtures/html/news-article.html");
const ARABIC: &[u8] = include_bytes!("../../core/tests/fixtures/html/arabic-windows-1256.html");

#[test]
fn an_htm_page_converts_to_docx_by_default_and_reports_what_it_removed() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "saved.page.htm", ARTICLE);
    let before = std::fs::read(&source).expect("source bytes");
    let output = run_on(&["convert"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let destination = directory.path().join("saved.page.docx");
    assert!(destination.is_file());
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert!(stdout_of(&output).contains("(HTML content; semantic/editable)"));
    let stderr = stderr_of(&output);
    for construct in [
        "scripts",
        "unsafe hyperlink target",
        "images",
        "embedded content",
    ] {
        assert!(
            stderr.contains(&format!("] {construct}:")),
            "{construct}: {stderr}"
        );
    }
    let summary = summarize_document(&read_docx(&destination).expect("reopens").document);
    assert!(summary
        .text_preview
        .contains("Council approves new riverside park"));
    assert_eq!(summary.hyperlinks, 2);
}

#[test]
fn json_summary_carries_html_diagnostics_with_counts() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "article.html", ARTICLE);
    let destination = directory.path().join("article.md");
    let output = iqleb()
        .args(["convert", "--json", "--to", "markdown", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("JSON HTML conversion");
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON summary");
    let diagnostics = value["results"][0]["document"]["diagnostics"]
        .as_array()
        .expect("diagnostics");
    let scripts = diagnostics
        .iter()
        .find(|diagnostic| diagnostic["construct"] == "scripts")
        .expect("scripts diagnostic");
    assert_eq!(scripts["code"], "unsafe-content");
    assert_eq!(
        scripts["message"],
        "Script elements were removed and never executed: 2."
    );
    let text = std::fs::read_to_string(&destination).expect("markdown");
    assert!(text.contains("# Council approves new riverside park"));
    assert!(!text.contains("dataLayer"));
}

#[test]
fn inspect_describes_the_page_without_converting_it() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "article.html", ARTICLE);
    let output = run_on(&["inspect"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let stdout = stdout_of(&output);
    assert!(
        stdout.contains("bounded semantic HTML inspection"),
        "{stdout}"
    );
    assert!(
        stdout.contains("warning [unsafe-content] scripts"),
        "{stdout}"
    );
    assert!(!directory.path().join("article.docx").exists());
}

#[test]
fn windows_1256_pages_stream_to_standard_output_as_plain_text() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "news.html", ARABIC);
    let output = run_on(&["convert", "--to", "plain-text", "-o", "-"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output),
        "أخبار اليوم\n\nمرحبا بكم في موقعنا، نتمنى لكم قراءة ممتعة.\n"
    );
}

#[test]
fn html_arrives_on_standard_input_with_an_explicit_source() {
    let directory = tempfile::tempdir().expect("tempdir");
    let destination = directory.path().join("stdin.docx");
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "html",
            "--to",
            "docx",
            "-o",
            destination.to_str().expect("UTF-8 test path"),
        ],
        ARTICLE,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(destination.is_file());
}

#[test]
fn hostile_nesting_refuses_without_replacing_an_existing_output() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(
        directory.path(),
        "deep.html",
        format!("{}x", "<div>".repeat(1000)),
    );
    let destination = write_file(directory.path(), "deep.docx", b"old complete output");
    let output = iqleb()
        .args(["convert", "--overwrite", "--json", "--to", "docx", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("refused HTML conversion");
    assert!(!output.status.success());
    assert_eq!(std::fs::read(&destination).unwrap(), b"old complete output");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON refusal");
    let result = &value["results"][0];
    assert_eq!(result["errorKind"], "document-refused");
    assert_eq!(result["errorFields"]["code"], "limit-exceeded");
    assert_eq!(result["errorFields"]["stage"], "html-read");
}

#[test]
fn the_formats_catalog_lists_html_with_its_three_targets() {
    let html = format_entry("html");
    assert_eq!(html["family"], "document");
    assert_eq!(
        html["acceptedExtensions"],
        serde_json::json!(["htm", "html"])
    );
    assert_eq!(
        html["allowedOutputs"],
        serde_json::json!(["docx", "markdown", "plain-text"])
    );
    assert_eq!(html["inputOnly"], false);
}
