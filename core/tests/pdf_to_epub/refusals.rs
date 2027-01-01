use crate::common::options::options_for;
use crate::pdf_to_docx_support::fixture;

use iqleb_core::{convert, IqlebError, OutputFormat};

use super::support::{convert_to_epub, image_page, text_page, write_pdf};

fn refusal(error: IqlebError) -> (&'static str, &'static str, String) {
    match error {
        IqlebError::DocumentRefused {
            code,
            stage,
            message,
            ..
        } => (code, stage, message),
        other => panic!("expected a document refusal, found {other:?}"),
    }
}

#[test]
fn an_all_image_pdf_is_refused_without_ocr_and_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "scan.pdf", &[image_page(), image_page()]);
    let error = convert_to_epub(&source, &directory).err().expect("refused");

    let (code, stage, message) = refusal(error);
    assert_eq!(code, "unsupported-content");
    assert_eq!(stage, "reflow");
    assert!(
        message.contains("EPUB") && message.contains("OCR"),
        "{message}"
    );
    assert!(!directory.path().join("converted.epub").exists());
}

#[test]
fn an_encrypted_pdf_is_refused_like_the_other_pdf_routes() {
    let directory = tempfile::tempdir().unwrap();
    let error = convert_to_epub(&fixture("encrypted.pdf"), &directory)
        .err()
        .expect("refused");

    let (code, stage, _) = refusal(error);
    assert_eq!(code, "encrypted");
    assert_eq!(stage, "pdf-budget");
    assert!(!directory.path().join("converted.epub").exists());
}

#[test]
fn active_and_external_content_is_refused_like_the_other_pdf_routes() {
    let directory = tempfile::tempdir().unwrap();
    for (name, expected) in [
        ("active-content.pdf", "active-content"),
        ("external-resource.pdf", "external-resource"),
    ] {
        let error = convert_to_epub(&fixture(name), &directory)
            .err()
            .expect("refused");
        assert_eq!(refusal(error).0, expected, "{name}");
    }
    assert!(!directory.path().join("converted.epub").exists());
}

#[test]
fn the_output_may_not_overwrite_the_pdf_source() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "book.pdf", &[text_page(&["Body"])]);
    let before = std::fs::read(&source).unwrap();
    let options = options_for(OutputFormat::Epub);
    let error = convert(&source, &source, &options, |_| {}).expect_err("refused");

    assert_eq!(error.kind(), "output-is-input");
    assert_eq!(std::fs::read(&source).unwrap(), before);
}
