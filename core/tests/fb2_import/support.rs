pub(super) use crate::common::rich::{
    base64, blocks, diagnostic_constructs, images, paragraph_texts, paragraphs, text, PNG,
};
use iqleb_core::rich_content::{read_fb2, Document, Fb2ReadError};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub(super) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("fb2")
        .join(name)
}

pub(super) fn copy_fixture(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixture(name), &path).expect("copy fixture");
    path
}

pub(super) fn book(description: &str, bodies: &str, binaries: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<FictionBook xmlns=\"http://www.gribuser.ru/xml/fictionbook/2.0\" xmlns:l=\"http://www.w3.org/1999/xlink\"><description><title-info><book-title>Test</book-title>{description}</title-info></description>{bodies}{binaries}</FictionBook>"
    )
}

pub(super) fn body(content: &str) -> String {
    book("", &format!("<body>{content}</body>"), "")
}

pub(super) fn write(dir: &Path, bytes: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join("book.fb2");
    std::fs::write(&path, bytes).expect("write book");
    path
}

pub(super) fn read_bytes(bytes: impl AsRef<[u8]>) -> Result<Document, Fb2ReadError> {
    let dir = TempDir::new().expect("tempdir");
    read_fb2(&write(dir.path(), bytes)).map(|report| report.document)
}

pub(super) fn read_book(text: &str) -> Document {
    read_bytes(text).expect("read fb2")
}

pub(super) fn refusal(bytes: impl AsRef<[u8]>) -> (&'static str, String) {
    let dir = TempDir::new().expect("tempdir");
    zipped_refusal(&write(dir.path(), bytes))
}

pub(super) fn zipped(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    use std::io::Write;
    let path = dir.join(name);
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).expect("create zip"));
    for (entry, bytes) in entries {
        writer
            .start_file(*entry, zip::write::SimpleFileOptions::default())
            .expect("start entry");
        writer.write_all(bytes).expect("write entry");
    }
    writer.finish().expect("finish zip");
    path
}

pub(super) fn zipped_refusal(path: &Path) -> (&'static str, String) {
    match read_fb2(path).expect_err("the book must be refused") {
        Fb2ReadError::Refused {
            code,
            stage,
            message,
            ..
        } => (code, format!("{stage}: {message}")),
        other => panic!("unexpected error {other}"),
    }
}
