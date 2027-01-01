use crate::common;

use common::{iqleb, run_with_stdin, stderr_of, stdout_of, write_file};
use iqleb_core::rich_content::{read_docx, summarize_document};

const UNICODE_RTL: &[u8] = include_bytes!("../../core/tests/fixtures/markdown/unicode-rtl.md");

#[test]
fn aliases_use_a_deterministic_default_name_and_reopen_as_docx() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.final.markdown", UNICODE_RTL);
    let source_before = std::fs::read(&source).expect("source before conversion");

    let first = iqleb()
        .arg("convert")
        .arg(&source)
        .output()
        .expect("default Markdown conversion");
    assert!(first.status.success(), "stderr: {}", stderr_of(&first));
    let first_path = directory.path().join("notes.final.docx");
    assert!(first_path.is_file());
    assert_eq!(std::fs::read(&source).unwrap(), source_before);
    assert!(
        stdout_of(&first).contains("(Markdown content; semantic/editable)"),
        "stdout: {}",
        stdout_of(&first)
    );

    let alias = write_file(directory.path(), "notes.md", UNICODE_RTL);
    let second_path = directory.path().join("explicit.docx");
    let second = iqleb()
        .args(["convert", "--to", "docx", "-o"])
        .arg(&second_path)
        .arg(&alias)
        .output()
        .expect("explicit Markdown conversion");
    assert!(second.status.success(), "stderr: {}", stderr_of(&second));
    assert_eq!(
        std::fs::read(&first_path).unwrap(),
        std::fs::read(&second_path).unwrap(),
        "DOCX bytes must not depend on the Markdown alias or output name"
    );

    let reopened = read_docx(&first_path).expect("DOC-3 reopens CLI output");
    let summary = summarize_document(&reopened.document);
    assert!(summary.text_preview.contains("تقرير مرحبا"));
    assert_eq!(summary.headings, 1);
    assert_eq!(summary.tables, 1);
}

#[test]
fn json_and_human_output_expose_markdown_warnings() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(
        directory.path(),
        "warnings.md",
        "> quoted\n\n- [x] task\n\n---\n",
    );
    let destination = directory.path().join("warnings.docx");

    let inspection = iqleb()
        .arg("inspect")
        .arg(&source)
        .output()
        .expect("Markdown inspection");
    assert!(
        inspection.status.success(),
        "stderr: {}",
        stderr_of(&inspection)
    );
    assert!(stdout_of(&inspection).contains("bounded semantic Markdown inspection"));
    assert!(stderr_of(&inspection).contains("Bounded semantic Markdown inspection"));
    assert!(stdout_of(&inspection).contains("warning [unsupported-content] block quote"));

    let json = iqleb()
        .args(["convert", "--json", "--to", "docx", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("JSON Markdown conversion");
    assert!(json.status.success(), "stderr: {}", stderr_of(&json));
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).expect("JSON summary");
    let document = &value["results"][0]["document"];
    assert!(document["pages"].is_null());
    assert_eq!(document["fallbackPages"], 0);
    assert_eq!(document["fidelity"], "markdown-semantic-editable");
    assert!(document["diagnostics"].as_array().unwrap().len() >= 3);
    assert!(document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|diagnostic| diagnostic["construct"] == "block quote"));

    let human_path = directory.path().join("human.docx");
    let human = iqleb()
        .args(["convert", "--to", "docx", "-o"])
        .arg(&human_path)
        .arg(&source)
        .output()
        .expect("human Markdown conversion");
    assert!(human.status.success(), "stderr: {}", stderr_of(&human));
    assert!(
        stderr_of(&human).contains("[unsupported-content] block quote"),
        "stderr: {}",
        stderr_of(&human)
    );
}

#[test]
fn invalid_utf8_refuses_without_replacing_an_existing_output() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "invalid.md", [b'o', b'k', 0xff]);
    let destination = write_file(directory.path(), "existing.docx", b"old complete output");
    let before = std::fs::read(&destination).unwrap();

    let output = iqleb()
        .args(["convert", "--overwrite", "--json", "--to", "docx", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("refused Markdown conversion");
    assert!(!output.status.success());
    assert_eq!(std::fs::read(&destination).unwrap(), before);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON refusal");
    let result = &value["results"][0];
    assert_eq!(result["status"], "failed");
    assert_eq!(result["errorKind"], "document-refused");
    assert_eq!(result["errorFields"]["code"], "invalid-utf8");
    assert_eq!(result["errorFields"]["stage"], "markdown-read");
    assert_eq!(result["errorFields"]["detailTag"], "document-refused");
}

#[test]
fn markdown_stdin_can_write_only_to_a_seekable_docx_path() {
    let directory = tempfile::tempdir().expect("tempdir");
    let destination = directory.path().join("stdin.docx");
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "markdown",
            "--to",
            "docx",
            "-o",
            destination.to_str().expect("UTF-8 test path"),
        ],
        UNICODE_RTL,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(destination.is_file());
    assert!(stdout_of(&output).contains("Markdown content; semantic/editable"));
}

#[test]
fn verify_refuses_an_unsupported_document_target_before_writing_anything() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.md", UNICODE_RTL);
    let destination = directory.path().join("notes.html");

    let output = iqleb()
        .args(["convert", "--verify", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("Markdown conversion with --verify");
    assert!(!output.status.success());
    assert!(
        !destination.exists(),
        "a refused --verify must not write the document"
    );
    assert!(
        !stdout_of(&output).contains("verified"),
        "stdout: {}",
        stdout_of(&output)
    );
    assert!(
        stderr_of(&output).contains("holds document content"),
        "stderr: {}",
        stderr_of(&output)
    );
}

#[test]
fn verify_checks_the_structure_of_docx_output() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.md", UNICODE_RTL);
    let verified = directory.path().join("verified.docx");
    let plain = directory.path().join("plain.docx");

    let output = iqleb()
        .args(["convert", "--verify", "-o"])
        .arg(&verified)
        .arg(&source)
        .output()
        .expect("Markdown conversion with --verify");
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("✓ verified (structural only)"),
        "stdout: {}",
        stdout_of(&output)
    );
    let unverified = iqleb()
        .args(["convert", "-o"])
        .arg(&plain)
        .arg(&source)
        .output()
        .expect("Markdown conversion");
    assert!(unverified.status.success());
    assert_eq!(
        std::fs::read(&verified).unwrap(),
        std::fs::read(&plain).unwrap()
    );
}

#[test]
fn verify_json_reports_the_structural_level() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "notes.md", UNICODE_RTL);
    let destination = directory.path().join("notes.docx");

    let output = iqleb()
        .args(["convert", "--verify", "--json", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("Markdown conversion with --verify --json");
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&output)).expect("JSON report");
    assert_eq!(
        report["results"][0]["verification"], "structural",
        "{report}"
    );
}
