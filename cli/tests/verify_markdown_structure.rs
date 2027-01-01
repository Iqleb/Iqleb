use crate::common;

use common::{run_on_two, stderr_of, stdout_of};

const PDF: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/pdf/page-tree-order.pdf"
);

fn verified_and_plain(source: impl AsRef<std::path::Path>, extension: &str) {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = source.as_ref();
    let verified = directory.path().join(format!("verified.{extension}"));
    let plain = directory.path().join(format!("plain.{extension}"));
    let output = run_on_two(&["convert", "--verify", "-o"], &verified, source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("✓ verified (structural only)"),
        "stdout: {}",
        stdout_of(&output)
    );
    let unverified = run_on_two(&["convert", "-o"], &plain, source);
    assert!(unverified.status.success());
    assert_eq!(
        std::fs::read(&verified).unwrap(),
        std::fs::read(&plain).unwrap()
    );
}

#[test]
fn verify_checks_pdf_to_markdown_and_docx_output() {
    verified_and_plain(PDF, "md");
    verified_and_plain(PDF, "docx");
}

#[test]
fn verify_checks_html_to_markdown_output() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = common::write_file(
        directory.path(),
        "page.html",
        "<h1>T</h1><p>one <b>two</b></p><ul><li>a</li></ul>",
    );
    verified_and_plain(source, "md");
}

#[test]
fn verify_reports_the_structural_level_in_json() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = common::write_file(directory.path(), "page.html", "<p>hello</p>");
    let destination = directory.path().join("page.md");
    let output = run_on_two(
        &["convert", "--verify", "--json", "-o"],
        &destination,
        &source,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stdout_of(&output).contains("\"verification\":\"structural\"")
            || stdout_of(&output).contains("\"verification\": \"structural\""),
        "stdout: {}",
        stdout_of(&output)
    );
}

#[test]
fn verify_still_refuses_document_routes_without_a_level() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = common::write_file(directory.path(), "page.html", "<p>hello</p>");

    for (name, args) in [
        (
            "page.txt",
            &["convert", "--verify", "--to", "plain-text", "-o"][..],
        ),
        ("page.docx", &["convert", "--verify", "-o"]),
    ] {
        let destination = directory.path().join(name);
        let output = run_on_two(args, &destination, &source);
        assert!(!output.status.success(), "{name}");
        assert!(!destination.exists(), "{name}");
        assert!(
            stderr_of(&output).contains("holds document content"),
            "{name}: {}",
            stderr_of(&output)
        );
    }
}
