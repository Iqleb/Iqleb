use crate::common;
use crate::pdf_to_docx::text_pdf;

use common::{no_staging_file_remains, run_on_two, stderr_of, write_file};
use std::path::{Path, PathBuf};

const LOSSY_MARKDOWN: &str = "# Title\n\n<div>raw html</div>\n";
const CLEAN_MARKDOWN: &str = "# Title\n\nbody\n";

fn lossy_docx(dir: &Path) -> PathBuf {
    crate::docx::write_docx(dir, "lossy.docx", 0)
}

fn refuse_json(input: &Path, to: &str, out: &Path) -> serde_json::Value {
    let output = run_on_two(
        &["convert", "--json", "--fail-on-loss", "--to", to, "-o"],
        out,
        input,
    );
    assert!(!output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["results"][0].clone()
}

#[test]
fn docx_to_markdown_with_unsupported_content_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = lossy_docx(dir.path());
    let out = dir.path().join("out.md");
    let result = refuse_json(&input, "md", &out);
    assert_eq!(result["status"], "failed");
    assert_eq!(result["errorKind"], "fidelity-loss");
    assert_eq!(result["errorFields"]["kinds"], "unsupported-content");
    assert!(!out.exists());
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn markdown_to_docx_with_raw_html_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "d.md", LOSSY_MARKDOWN);
    let out = dir.path().join("out.docx");
    let result = refuse_json(&input, "docx", &out);
    assert_eq!(result["errorKind"], "fidelity-loss");
    assert_eq!(result["errorFields"]["kinds"], "unsupported-content");
    assert!(!out.exists());
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn pdf_to_docx_is_refused_for_its_reflow() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "r.pdf", text_pdf("Report"));
    let out = dir.path().join("out.docx");
    let result = refuse_json(&input, "docx", &out);
    assert_eq!(result["errorKind"], "fidelity-loss");
    assert_eq!(result["errorFields"]["kinds"], "fidelity-loss");
    assert!(!out.exists());
    assert!(no_staging_file_remains(dir.path()));
}

#[test]
fn a_refusal_keeps_an_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "d.md", LOSSY_MARKDOWN);
    let out = write_file(dir.path(), "out.docx", "previous");
    let output = run_on_two(
        &[
            "convert",
            "--overwrite",
            "--fail-on-loss",
            "--to",
            "docx",
            "-o",
        ],
        &out,
        &input,
    );
    assert!(!output.status.success());
    assert!(stderr_of(&output).contains("unsupported-content"));
    assert_eq!(std::fs::read(&out).unwrap(), b"previous");
}

#[test]
fn a_clean_markdown_converts_to_docx_and_back_under_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "d.md", CLEAN_MARKDOWN);
    let docx = dir.path().join("d.docx");
    let made = run_on_two(
        &["convert", "--fail-on-loss", "--to", "docx", "-o"],
        &docx,
        &input,
    );
    assert!(made.status.success(), "{}", stderr_of(&made));
    assert!(docx.exists());
    let back = dir.path().join("back.md");
    let output = run_on_two(
        &["convert", "--fail-on-loss", "--to", "md", "-o"],
        &back,
        &docx,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(back.exists());
}

#[test]
fn a_batch_refuses_only_the_lossy_document() {
    let dir = tempfile::tempdir().unwrap();
    let lossy = write_file(dir.path(), "a.md", LOSSY_MARKDOWN);
    let clean = write_file(dir.path(), "b.md", CLEAN_MARKDOWN);
    let output = run_on_two(
        &["convert", "--fail-on-loss", "--to", "docx"],
        &lossy,
        &clean,
    );
    assert!(!output.status.success());
    assert!(!dir.path().join("a.docx").exists());
    assert!(dir.path().join("b.docx").exists());
}

#[test]
fn a_skewed_odp_shape_is_refused_and_a_turned_one_is_not() {
    let dir = tempfile::tempdir().unwrap();
    for (transform, refused) in [
        ("skewX (0.2) rotate (-0.3)", true),
        ("rotate (-0.3)", false),
    ] {
        let input = write_file(
            dir.path(),
            "deck.fodp",
            format!(
                "<?xml version=\"1.0\"?><office:document xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:version=\"1.3\" office:mimetype=\"application/vnd.oasis.opendocument.presentation\"><office:body><office:presentation><draw:page draw:name=\"A\"><draw:rect svg:width=\"7cm\" svg:height=\"2cm\" draw:transform=\"{transform}\"/></draw:page></office:presentation></office:body></office:document>"
            ),
        );
        let output = dir.path().join("deck.pptx");
        let run = run_on_two(&["convert", "--fail-on-loss", "-o"], &output, &input);
        assert_eq!(!run.status.success(), refused, "{}", stderr_of(&run));
        assert_eq!(!output.exists(), refused);
    }
}
