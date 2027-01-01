use crate::common::options::options_for;
use iqleb_core::{convert, ConversionCancellation, IqlebError, OutputFormat};

use super::support::{fixture, lines, output, to_plain_text, write_pdf};

fn refusal(error: IqlebError) -> (String, String) {
    match error {
        IqlebError::DocumentRefused { code, message, .. } => (code.to_owned(), message),
        other => panic!("expected a document refusal, got {other:?}"),
    }
}

#[test]
fn encrypted_and_malformed_pdfs_refuse_as_they_do_for_docx() {
    let directory = tempfile::tempdir().expect("directory");
    for name in ["encrypted.pdf", "malformed.pdf", "active-content.pdf"] {
        let source = fixture(name);
        let text = output(&directory, "refused.txt");
        let docx = output(&directory, "refused.docx");
        let options = options_for(OutputFormat::Docx);

        let text_error = to_plain_text(&source, &text).expect_err("plain text refuses");
        let docx_error = convert(&source, &docx, &options, |_| {}).expect_err("DOCX refuses");

        assert_eq!(refusal(text_error), refusal(docx_error), "{name}");
        assert!(!text.exists());
    }
}

#[test]
fn cancellation_stops_the_conversion_and_leaves_no_output() {
    let directory = tempfile::tempdir().expect("directory");
    let content = lines(&[(72, 720, "Cancelled")]);
    let source = write_pdf(&directory, "cancel.pdf", &[content]);
    let destination = output(&directory, "cancel.txt");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let options = options_for(OutputFormat::PlainText);

    let error = iqleb_core::convert_with_cancellation(
        &source,
        &destination,
        &options,
        &cancellation,
        |_| {},
    )
    .expect_err("cancelled conversion fails");

    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error:?}");
    assert!(!destination.exists());
}
