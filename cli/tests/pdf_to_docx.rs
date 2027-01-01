use crate::common;

use common::{iqleb, run_with_stdin, stderr_of, stdout_of, write_file};

pub(crate) fn text_pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F1 12 Tf 1 0 0 1 72 720 Tm ({text}) Tj ET");
    format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n\
trailer << /Root 1 0 R >>\n%%EOF\n",
        content.len(),
        content
    )
    .into_bytes()
}

fn encrypted_pdf() -> &'static [u8] {
    b"%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n\
trailer << /Root 1 0 R /Encrypt 9 0 R >>\n%%EOF\n"
}

#[test]
fn per_page_limit_refusals_name_the_page_in_json() {
    let directory = tempfile::tempdir().unwrap();
    let cases = [
        (
            text_pdf(&"x".repeat(4_097)),
            "a string on page 1 is longer than 4,096 bytes",
        ),
        (
            text_pdf(&format!("x) Tj ET {}BT (y", "BT ET ".repeat(100_000))),
            "page 1 has more than 200,000 content tokens (operands and operators)",
        ),
    ];
    for (index, (pdf, detail)) in cases.into_iter().enumerate() {
        let source = write_file(directory.path(), &format!("limit{index}.pdf"), pdf);
        let output = iqleb()
            .args(["convert", "--json", "--to", "docx", "-o"])
            .arg(directory.path().join(format!("limit{index}.docx")))
            .arg(&source)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let result = &value["results"][0];
        assert_eq!(result["errorKind"], "document-refused");
        assert_eq!(result["errorFields"]["code"], "limit-exceeded");
        assert_eq!(result["errorFields"]["stage"], "pdf-content");
        assert_eq!(result["errorFields"]["detail"], detail);
        assert!(result["error"].as_str().unwrap().ends_with(detail));
    }
}

#[test]
fn invalid_contents_array_reports_typed_json_and_preserves_destination() {
    let directory = tempfile::tempdir().unwrap();
    let pdf = String::from_utf8(text_pdf("First"))
        .unwrap()
        .replace("/Contents 4 0 R", "/Contents [4 0 R 99 0 R]");
    let source = write_file(directory.path(), "array.pdf", pdf);
    let destination = write_file(directory.path(), "existing.docx", b"sentinel");
    let output = iqleb()
        .args(["convert", "--overwrite", "--json", "--to", "docx", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &value["results"][0];
    assert_eq!(result["status"], "failed");
    assert_eq!(result["errorKind"], "document-refused");
    assert_eq!(result["errorFields"]["code"], "unsupported-content");
    assert_eq!(result["errorFields"]["stage"], "pdf-contents");
    assert_eq!(std::fs::read(destination).unwrap(), b"sentinel");
}

#[test]
fn default_conversion_is_deterministic_reflowed_and_independently_reopened() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(
        directory.path(),
        "report.final.pdf",
        text_pdf("Editable PDF text"),
    );
    let source_before = std::fs::read(&source).expect("source before conversion");

    let first = iqleb()
        .arg("convert")
        .arg(&source)
        .output()
        .expect("default PDF conversion");
    assert!(first.status.success(), "stderr: {}", stderr_of(&first));
    let first_path = directory.path().join("report.final.docx");
    assert!(first_path.is_file(), "default name must replace only .pdf");
    assert_eq!(
        std::fs::read(&source).expect("source after conversion"),
        source_before,
        "conversion must keep the PDF input unchanged"
    );
    assert!(
        stdout_of(&first).contains("(1 page; reflowed/editable)"),
        "stdout: {}",
        stdout_of(&first)
    );
    assert!(
        stderr_of(&first).contains("warning: [fidelity-loss] PDF fixed-page geometry"),
        "stderr: {}",
        stderr_of(&first)
    );

    let second_path = directory.path().join("explicit.docx");
    let second = iqleb()
        .args(["convert", "--to", "docx", "-o"])
        .arg(&second_path)
        .arg(&source)
        .output()
        .expect("explicit PDF conversion");
    assert!(second.status.success(), "stderr: {}", stderr_of(&second));
    assert_eq!(
        std::fs::read(&first_path).expect("first DOCX"),
        std::fs::read(&second_path).expect("second DOCX"),
        "DOCX bytes must not depend on output naming"
    );

    let inspection = iqleb()
        .arg("inspect")
        .arg(&first_path)
        .output()
        .expect("inspect generated DOCX");
    assert!(
        inspection.status.success(),
        "stderr: {}",
        stderr_of(&inspection)
    );
    let inspection_stdout = stdout_of(&inspection);
    assert!(inspection_stdout.contains("semantic DOCX inspection (read-only"));
    assert!(inspection_stdout.contains("Editable PDF text"));
}

#[test]
fn json_summary_preserves_document_fidelity_and_diagnostics() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "source.pdf", text_pdf("JSON report"));
    let destination = directory.path().join("result.docx");

    let output = iqleb()
        .args(["convert", "--json", "--to", "docx", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("JSON PDF conversion");
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON summary");
    let result = &value["results"][0];
    assert_eq!(result["status"], "converted");
    assert!(result.get("rows").is_none(), "documents have no row count");
    assert_eq!(result["document"]["pages"], 1);
    assert_eq!(result["document"]["fallbackPages"], 0);
    assert_eq!(result["document"]["fidelity"], "reflowed-editable");
    assert_eq!(
        result["document"]["diagnostics"][0]["code"],
        "fidelity-loss"
    );
    assert_eq!(result["document"]["diagnostics"][0]["action"], "flattened");
}

#[test]
fn refusals_keep_code_and_stage_in_json_and_never_create_output() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "encrypted.pdf", encrypted_pdf());
    let destination = directory.path().join("refused.docx");

    let output = iqleb()
        .args(["convert", "--json", "--to", "docx", "-o"])
        .arg(&destination)
        .arg(&source)
        .output()
        .expect("refused PDF conversion");
    assert!(!output.status.success(), "encrypted PDF must refuse");
    assert!(!destination.exists(), "a refusal must not commit a DOCX");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON refusal");
    let result = &value["results"][0];
    assert_eq!(result["status"], "failed");
    assert_eq!(result["errorKind"], "document-refused");
    assert_eq!(result["errorFields"]["code"], "encrypted");
    assert_eq!(result["errorFields"]["stage"], "pdf-budget");
    let message = result["error"].as_str().expect("error text");
    assert!(
        message.ends_with(
            "this PDF is encrypted (password or permission protection) and Iqleb does not read encrypted PDFs; save an unprotected copy, for example by printing it to PDF, and convert that"
        ),
        "{message}"
    );
    assert!(!message.contains("shared boundary"), "{message}");
}

#[test]
fn only_a_same_format_document_refusal_says_already_in_that_format() {
    let directory = tempfile::tempdir().expect("tempdir");
    let markdown = write_file(directory.path(), "notes.md", "# Notes\n");
    for (source, to, name, reason) in [
        (&markdown, "pdf", "notes.pdf", "unsupported-pair"),
        (&markdown, "markdown", "copy.md", "same-family"),
    ] {
        let destination = directory.path().join(name);
        let output = iqleb()
            .args(["convert", "--json", "--to", to, "-o"])
            .arg(&destination)
            .arg(source)
            .output()
            .expect("refused document conversion");
        assert!(!output.status.success(), "{name} must be refused");
        assert!(!destination.exists(), "a refusal must not write {name}");
        let value: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("JSON refusal");
        let result = &value["results"][0];
        assert_eq!(result["errorKind"], "unsupported-conversion");
        assert_eq!(result["errorFields"]["reason"], reason);
        let message = result["error"].as_str().expect("refusal message");
        assert_eq!(
            message.contains("already in that format"),
            reason == "same-family",
            "{message}"
        );
    }
}

#[test]
fn pdf_inspection_and_stdin_to_file_are_exposed_but_docx_stdout_is_refused() {
    let directory = tempfile::tempdir().expect("tempdir");
    let pdf = text_pdf("Inspect and pipe");
    let source = write_file(directory.path(), "inspect.pdf", &pdf);

    let human = iqleb()
        .arg("inspect")
        .arg(&source)
        .output()
        .expect("human PDF inspection");
    assert!(human.status.success(), "stderr: {}", stderr_of(&human));
    let human_stdout = stdout_of(&human);
    assert!(human_stdout.contains("bounded semantic PDF inspection"));
    assert!(human_stdout.contains("pages:   1"));
    assert!(human_stdout.contains("preview:  Inspect and pipe"));

    let json = iqleb()
        .args(["inspect", "--json"])
        .arg(&source)
        .output()
        .expect("JSON PDF inspection");
    assert!(json.status.success(), "stderr: {}", stderr_of(&json));
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).expect("inspection JSON");
    assert_eq!(value["format"], "pdf");
    assert_eq!(value["family"], "document");
    assert_eq!(value["pdf"]["pages"], 1);
    assert!(value["document"].is_null());

    let piped_path = directory.path().join("stdin.docx");
    let piped = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "pdf",
            "--to",
            "docx",
            "-o",
            piped_path.to_str().unwrap(),
        ],
        &pdf,
    );
    assert!(piped.status.success(), "stderr: {}", stderr_of(&piped));
    assert!(piped_path.is_file());
    assert!(stdout_of(&piped).contains("standard input"));
    assert!(stdout_of(&piped).contains("1 page; reflowed/editable"));

    let stdout_refusal = iqleb()
        .args(["convert", "--to", "docx", "-o", "-"])
        .arg(&source)
        .output()
        .expect("DOCX stdout refusal");
    assert!(!stdout_refusal.status.success());
    assert!(
        stdout_refusal.stdout.is_empty(),
        "binary output must stay empty"
    );
    assert!(
        stderr_of(&stdout_refusal).contains("needs a seekable file"),
        "stderr: {}",
        stderr_of(&stdout_refusal)
    );
}
