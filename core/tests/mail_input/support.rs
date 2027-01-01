pub use crate::common::rich::{blocks, paragraph_texts, text};
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{read_mail_bytes, Document, DocumentBlock, MailKind, MailReadError};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

pub const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mail")
        .join(name)
}

pub fn fixture_bytes(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).expect("read fixture")
}

pub fn eml(bytes: impl AsRef<[u8]>) -> Document {
    read_mail_bytes(bytes.as_ref(), MailKind::Eml, &|| false)
        .expect("EML reads")
        .document
}

pub fn mbox(bytes: impl AsRef<[u8]>) -> Document {
    read_mail_bytes(bytes.as_ref(), MailKind::Mbox, &|| false)
        .expect("MBOX reads")
        .document
}

pub fn refusal(bytes: impl AsRef<[u8]>, kind: MailKind) -> (&'static str, String) {
    match read_mail_bytes(bytes.as_ref(), kind, &|| false).expect_err("the mail must be refused") {
        MailReadError::Refused {
            code,
            stage,
            message,
        } => (code, format!("{stage}: {message}")),
        MailReadError::Cancelled => panic!("unexpected cancellation"),
    }
}

pub fn message(headers: &str, body: &str) -> Vec<u8> {
    format!("From: a@example.com\nTo: b@example.com\nSubject: test\n{headers}\n{body}").into_bytes()
}

pub fn subject_of(headers: &str) -> String {
    let document = eml(format!("From: a@example.com\n{headers}\nbody\n"));
    paragraph_texts(&document).remove(0)
}

pub fn subject(raw: &[u8], charset: &str) -> (String, Vec<String>) {
    let rest = format!("\nContent-Type: text/plain; charset={charset}\n\nbody\n");
    let document = eml([b"Subject: ", raw, rest.as_bytes()].concat());
    (paragraph_texts(&document).remove(0), reasons(&document))
}

pub fn headings(document: &Document) -> Vec<String> {
    blocks(document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) if paragraph.style.heading.is_some() => {
                Some(text(paragraph))
            }
            _ => None,
        })
        .filter(|heading| heading.starts_with("Message "))
        .collect()
}

pub fn all_text(document: &Document) -> String {
    paragraph_texts(document).join("\n")
}

pub fn reasons(document: &Document) -> Vec<String> {
    document
        .diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.reason.as_ref().map(|reason| reason.id.clone()))
        .collect()
}

pub fn run(input: &Path, output: &Path, to: OutputFormat) -> Result<(), IqlebError> {
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    convert(input, output, &options, |_| {}).map(|_| ())
}

pub fn convert_bytes(name: &str, bytes: &[u8], to: OutputFormat) -> Result<String, IqlebError> {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join(name);
    std::fs::write(&input, bytes).expect("write mail input");
    let output = directory.path().join(format!("out.{}", to.extension()));
    run(&input, &output, to)?;
    Ok(std::fs::read_to_string(output).expect("text output"))
}

pub fn convert_fixture(name: &str, to: OutputFormat) -> String {
    convert_bytes(name, &fixture_bytes(name), to).expect("conversion succeeds")
}
