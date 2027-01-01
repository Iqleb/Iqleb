use super::support::*;
use crate::common::convert_to;
use iqleb_core::rich_content::read_fb2;
use iqleb_core::OutputFormat;
use tempfile::TempDir;

fn sample() -> String {
    body("<section><title><p>Zipped</p></title><p>inside an archive</p></section>")
}

#[test]
fn a_zipped_book_reads_as_the_plain_book_does() {
    let dir = TempDir::new().expect("tempdir");
    let plain = read_fb2(&write(dir.path(), sample())).expect("plain");
    let path = zipped(
        dir.path(),
        "book.fb2.zip",
        &[("inner.fb2", sample().as_bytes())],
    );
    let report = read_fb2(&path).expect("zipped");
    assert_eq!(report.document, plain.document);
    assert_eq!(report.encoding, plain.encoding);
}

#[test]
fn a_zipped_book_converts_to_the_same_targets_as_fb2() {
    let dir = TempDir::new().expect("tempdir");
    let plain = write(dir.path(), sample());
    let path = zipped(
        dir.path(),
        "zipped.fb2.zip",
        &[("inner.fb2", sample().as_bytes())],
    );
    let text_of =
        |input, output| std::fs::read_to_string(convert_to(input, output)).expect("converted text");
    for output in [OutputFormat::Markdown, OutputFormat::PlainText] {
        assert_eq!(text_of(&path, output), text_of(&plain, output));
    }
    let docx = convert_to(&path, OutputFormat::Docx);
    assert!(std::fs::read(docx).expect("docx").starts_with(b"PK"));
}

#[test]
fn the_entry_name_case_folder_and_other_entries_do_not_matter() {
    let dir = TempDir::new().expect("tempdir");
    let source = sample();
    let path = zipped(
        dir.path(),
        "book.FB2.ZIP",
        &[
            ("books/Inner.FB2", source.as_bytes()),
            ("cover.jpg", b"not read"),
            ("readme.txt", b"not read"),
        ],
    );
    assert_eq!(
        paragraph_texts(&read_fb2(&path).expect("zipped").document),
        ["Zipped", "inside an archive"]
    );
}

#[test]
fn an_archive_without_a_book_is_refused_by_name() {
    let dir = TempDir::new().expect("tempdir");
    let path = zipped(dir.path(), "book.fb2.zip", &[("readme.txt", b"hello")]);
    let (code, message) = zipped_refusal(&path);
    assert_eq!(code, "unsupported-content");
    assert!(message.contains("holds no .fb2 entry"), "{message}");
    assert!(message.contains("exactly one"), "{message}");
}

#[test]
fn an_archive_with_two_books_is_refused_by_name() {
    let dir = TempDir::new().expect("tempdir");
    let source = sample();
    let path = zipped(
        dir.path(),
        "book.fb2.zip",
        &[("a.fb2", source.as_bytes()), ("b.fb2", source.as_bytes())],
    );
    let (code, message) = zipped_refusal(&path);
    assert_eq!(code, "unsupported-content");
    assert!(message.contains("holds 2 .fb2 entries"), "{message}");
}

#[test]
fn a_file_that_is_not_a_zip_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("book.fb2.zip");
    std::fs::write(&path, sample()).expect("write");
    assert_eq!(zipped_refusal(&path).0, "malformed");
}

#[test]
fn a_zipped_book_that_is_not_fictionbook_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let path = zipped(dir.path(), "book.fb2.zip", &[("a.fb2", b"<html/>")]);
    assert_eq!(zipped_refusal(&path).0, "malformed");
}

#[test]
fn an_entry_that_expands_past_the_package_limits_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let bomb = vec![b' '; 65 * 1024 * 1024];
    let path = zipped(dir.path(), "book.fb2.zip", &[("a.fb2", &bomb)]);
    assert_eq!(zipped_refusal(&path).0, "limit-exceeded");
}

#[test]
fn unsafe_and_nested_entries_are_refused() {
    let dir = TempDir::new().expect("tempdir");
    let source = sample();
    let traversal = zipped(dir.path(), "a.fb2.zip", &[("../a.fb2", source.as_bytes())]);
    assert_eq!(zipped_refusal(&traversal).0, "unsafe-path");
    let nested = zipped(
        dir.path(),
        "b.fb2.zip",
        &[("a.fb2", source.as_bytes()), ("inner.zip", b"PK")],
    );
    assert_eq!(zipped_refusal(&nested).0, "unsupported-feature");
    let executable = zipped(
        dir.path(),
        "c.fb2.zip",
        &[("a.fb2", source.as_bytes()), ("run.exe", b"MZ")],
    );
    assert_eq!(zipped_refusal(&executable).0, "active-content");
}

#[test]
fn a_truncated_archive_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let path = zipped(
        dir.path(),
        "book.fb2.zip",
        &[("a.fb2", sample().as_bytes())],
    );
    let bytes = std::fs::read(&path).expect("read");
    std::fs::write(&path, &bytes[..bytes.len() - 10]).expect("truncate");
    assert_eq!(zipped_refusal(&path).0, "malformed");
}
