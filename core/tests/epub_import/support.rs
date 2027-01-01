pub(super) use crate::common::rich::{
    blocks, diagnostic_constructs, paragraph_texts, paragraphs, tables, text, PNG,
};
use iqleb_core::rich_content::{read_epub, Document, EpubReadError};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub(super) const CONTAINER: &str = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

pub(super) struct Entry {
    pub(super) name: String,
    pub(super) bytes: Vec<u8>,
}

pub(super) fn entry(name: &str, bytes: impl AsRef<[u8]>) -> Entry {
    Entry {
        name: name.to_owned(),
        bytes: bytes.as_ref().to_vec(),
    }
}

pub(super) fn xhtml(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\">\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>t</title></head><body>{body}</body></html>"
    )
}

pub(super) fn opf(version: &str, metadata: &str, manifest: &str, spine: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"{version}\" unique-identifier=\"id\">\n<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{metadata}</metadata>\n<manifest>{manifest}</manifest>\n{spine}\n</package>"
    )
}

pub(super) fn chapter_manifest(count: usize) -> (String, String) {
    let manifest = (1..=count)
        .map(|n| {
            format!(r#"<item id="c{n}" href="ch{n}.xhtml" media-type="application/xhtml+xml"/>"#)
        })
        .collect::<String>();
    let spine = (1..=count)
        .map(|n| format!(r#"<itemref idref="c{n}"/>"#))
        .collect::<String>();
    (manifest, format!("<spine>{spine}</spine>"))
}

pub(super) fn book(chapters: &[&str]) -> Vec<Entry> {
    let (manifest, spine) = chapter_manifest(chapters.len());
    let mut entries = vec![
        entry("META-INF/container.xml", CONTAINER),
        entry(
            "OEBPS/content.opf",
            opf(
                "3.0",
                "<dc:title>Test Book</dc:title><dc:creator>A. Writer</dc:creator><dc:language>en</dc:language>",
                &manifest,
                &spine,
            ),
        ),
    ];
    for (index, body) in chapters.iter().enumerate() {
        entries.push(entry(&format!("OEBPS/ch{}.xhtml", index + 1), xhtml(body)));
    }
    entries
}

pub(super) fn write(dir: &Path, name: &str, entries: &[Entry]) -> PathBuf {
    let path = dir.join(name);
    let mut writer = ZipWriter::new(File::create(&path).expect("create epub"));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.start_file("mimetype", stored).expect("mimetype");
    writer.write_all(b"application/epub+zip").expect("mimetype");
    for entry in entries {
        writer
            .start_file(&entry.name, SimpleFileOptions::default())
            .expect("start entry");
        writer.write_all(&entry.bytes).expect("write entry");
    }
    writer.finish().expect("finish epub");
    path
}

pub(super) fn read_book(chapters: &[&str]) -> Document {
    let dir = TempDir::new().expect("tempdir");
    let path = write(dir.path(), "book.epub", &book(chapters));
    read_epub(&path).expect("read epub").document
}

pub(super) fn read_entries(entries: &[Entry]) -> Result<Document, EpubReadError> {
    let dir = TempDir::new().expect("tempdir");
    let path = write(dir.path(), "book.epub", entries);
    read_epub(&path).map(|report| report.document)
}

pub(super) fn refusal(entries: &[Entry]) -> (&'static str, String) {
    match read_entries(entries).expect_err("the package must be refused") {
        EpubReadError::Refused {
            code,
            message,
            stage,
            ..
        } => (code, format!("{stage}: {message}")),
        other => panic!("unexpected error {other}"),
    }
}
