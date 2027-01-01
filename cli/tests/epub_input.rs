use crate::common::{run_on, stderr_of, write_file};
use crate::formats_plain_text::format_entry;

const BOOK: &[u8] = include_bytes!("fixtures/book.epub");

#[test]
fn epub_converts_to_docx_by_default_and_to_text_targets_on_request() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "book.epub", BOOK);

    let default = run_on(&["convert"], &source);
    assert!(default.status.success(), "stderr: {}", stderr_of(&default));
    assert!(std::fs::read(directory.path().join("book.docx"))
        .expect("book.docx")
        .starts_with(b"PK"));

    let markdown = run_on(&["convert", "--to", "markdown", "-o", "-"], &source);
    assert!(
        markdown.status.success(),
        "stderr: {}",
        stderr_of(&markdown)
    );
    assert!(stderr_of(&markdown).contains("→ stdout (EPUB content"));
    let text = String::from_utf8(markdown.stdout).expect("utf-8");
    assert!(text.contains("# H"), "{text}");

    let plain = run_on(&["convert", "--to", "plain-text", "-o", "-"], &source);
    assert!(plain.status.success(), "stderr: {}", stderr_of(&plain));
    let text = String::from_utf8(plain.stdout).expect("utf-8");
    assert!(text.starts_with("H\n"), "{text}");
    assert!(!text.contains('#'), "{text}");
}

#[test]
fn epub_is_listed_as_a_stable_document_format() {
    let entry = format_entry("epub");
    assert_eq!(entry["family"], "document");
    assert_eq!(entry["inputOnly"], false);
    assert_eq!(
        entry["allowedOutputs"],
        serde_json::json!(["docx", "markdown", "plain-text", "html"])
    );
}
