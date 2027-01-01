use crate::common::{run_on, run_on_two, stderr_of, write_file};
use crate::formats_plain_text::format_entry;

const BOOK: &[u8] = include_bytes!("fixtures/book.fb2.zip");
const TWO_BOOKS: &[u8] = include_bytes!("fixtures/two-books.fb2.zip");
const NO_BOOK: &[u8] = include_bytes!("fixtures/no-book.fb2.zip");

#[test]
fn a_zipped_book_converts_to_docx_markdown_and_plain_text() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "novel.fb2.zip", BOOK);

    let default = run_on(&["convert"], &source);
    assert!(default.status.success(), "stderr: {}", stderr_of(&default));
    assert!(std::fs::read(directory.path().join("novel.docx"))
        .expect("novel.docx")
        .starts_with(b"PK"));

    let markdown = directory.path().join("novel.md");
    let output = run_on_two(&["convert", "--to", "markdown", "-o"], &markdown, &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let text = std::fs::read_to_string(markdown).expect("novel.md");
    assert!(text.contains("# Zipped Chapter"), "{text}");
    assert!(text.contains("hello from a zip"), "{text}");

    let output = run_on(&["convert", "--to", "plain-text", "-o", "-"], &source);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let text = String::from_utf8(output.stdout).expect("utf-8");
    assert!(text.contains("Zipped Chapter"), "{text}");
    assert!(text.contains("hello from a zip"), "{text}");
}

#[test]
fn an_archive_with_no_book_or_two_books_is_refused_by_name() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (name, bytes, expected) in [
        ("none.fb2.zip", NO_BOOK, "holds no .fb2 entry"),
        ("two.fb2.zip", TWO_BOOKS, "holds 2 .fb2 entries"),
    ] {
        let source = write_file(directory.path(), name, bytes);
        let output = run_on(&["convert", "--to", "plain-text", "-o", "-"], &source);
        assert!(!output.status.success(), "{name}");
        assert!(
            stderr_of(&output).contains(expected),
            "{name}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn a_folder_of_zipped_books_suggests_and_accepts_the_two_part_glob() {
    let directory = tempfile::tempdir().expect("tempdir");
    let folder = directory.path().join("shelf");
    std::fs::create_dir(&folder).expect("folder");
    write_file(&folder, "novel.fb2.zip", BOOK);
    write_file(&folder, "ignored.txt.bak", b"x");

    let refused = run_on(&["convert", "--to", "plain-text"], &folder);
    assert!(!refused.status.success());
    assert!(
        stderr_of(&refused).contains("/*.fb2.zip'"),
        "{}",
        stderr_of(&refused)
    );

    let glob = folder.join("*.fb2.zip");
    let output = run_on(&["convert", "--to", "plain-text"], &glob);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let text = std::fs::read_to_string(folder.join("novel.txt")).expect("novel.txt");
    assert!(text.contains("hello from a zip"), "{text}");
}

#[test]
fn formats_lists_fb2_zip_beside_fb2() {
    let entry = format_entry("fb2");
    assert_eq!(
        entry["acceptedExtensions"],
        serde_json::json!(["fb2", "fb2.zip"])
    );
    let zip = format_entry("zip");
    assert_eq!(zip["acceptedExtensions"], serde_json::json!(["zip"]));
}
