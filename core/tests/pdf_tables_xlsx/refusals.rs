use std::fs;

use iqleb_core::IqlebError;

use crate::pdf_to_docx_support::fixture;

use super::support::{to_xlsx, to_xlsx_cancelled, write_grid_pdf, write_pages};

fn refusal(error: IqlebError) -> (String, String) {
    match error {
        IqlebError::DocumentRefused { code, message, .. } => (code.to_owned(), message),
        other => panic!("expected a document refusal, found {other:?}"),
    }
}

fn convert_fixture(
    name: &str,
) -> (
    Result<iqleb_core::ConvertReport, IqlebError>,
    std::path::PathBuf,
) {
    let directory = tempfile::tempdir().unwrap().keep();
    let input = directory.join(name);
    fs::copy(fixture(name), &input).unwrap();
    to_xlsx(&input)
}

#[test]
fn a_pdf_with_text_but_no_grid_is_refused_saying_what_was_and_was_not_detected() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_pages(
        &directory,
        "prose.pdf",
        "",
        &["BT /F1 12 Tf 72 720 Td (A paragraph of prose) Tj ET".to_owned()],
    );
    let (result, output) = to_xlsx(&input);
    let (code, message) = refusal(result.expect_err("no table"));
    assert_eq!(code, "no-table-detected");
    assert!(
        message.contains("no table was detected in 1 page(s)"),
        "{message}"
    );
    assert!(
        message.contains("1 hold text that is not one rectangular grid"),
        "{message}"
    );
    assert!(message.contains("0 hold only a picture"), "{message}");
    assert!(
        message.ends_with(
            "A table is detected from text aligned in one rectangular grid or from a grid of ruling lines"
        ),
        "{message}"
    );
    assert!(!output.exists());
}

#[test]
fn a_scanned_pdf_is_refused_naming_the_picture_pages() {
    let (result, output) = convert_fixture("image-only.pdf");
    let (code, message) = refusal(result.expect_err("scanned"));
    assert_eq!(code, "no-table-detected");
    assert!(message.contains("1 hold only a picture"), "{message}");
    assert!(
        message.contains("no text is recognised from pictures"),
        "{message}"
    );
    assert!(!output.exists());
}

#[test]
fn an_encrypted_pdf_is_refused_as_in_the_other_pdf_routes() {
    let (result, output) = convert_fixture("encrypted.pdf");
    let (code, _) = refusal(result.expect_err("encrypted"));
    assert_eq!(code, "encrypted");
    assert!(!output.exists());
}

#[test]
fn a_malformed_pdf_is_refused_as_in_the_other_pdf_routes() {
    let (result, output) = convert_fixture("malformed.pdf");
    result.expect_err("malformed");
    assert!(!output.exists());
}

#[test]
fn a_cancelled_conversion_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(
        &directory,
        "cancel.pdf",
        &[&["A", "B"], &["C", "D"], &["E", "F"]],
    );
    let (result, output) = to_xlsx_cancelled(&input);
    assert!(result.is_err());
    assert!(!output.exists());
}

#[test]
fn an_existing_destination_survives_a_refusal() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_pages(
        &directory,
        "keep.pdf",
        "",
        &["BT /F1 12 Tf 72 720 Td (Prose) Tj ET".to_owned()],
    );
    let output = input.with_extension("xlsx");
    fs::write(&output, b"earlier").unwrap();
    let (result, _) = to_xlsx(&input);
    result.expect_err("no table");
    assert_eq!(fs::read(&output).unwrap(), b"earlier");
}
