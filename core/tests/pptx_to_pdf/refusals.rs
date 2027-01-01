use crate::common::options::options_for;
use iqleb_core::{
    convert_on_existing, convert_with_cancellation, ConversionCancellation, ConvertOptions,
    IqlebError, OnExisting,
};

use super::support::*;

fn directory_entries(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn fail_on_loss_refuses_and_leaves_the_destination_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("deck.pdf");
    std::fs::write(&output, b"previous").unwrap();
    let options = ConvertOptions {
        fail_on_loss: true,
        ..pdf_options()
    };
    let error = iqleb_core::convert(&render_deck("unsupported-chart"), &output, &options, |_| {})
        .unwrap_err();
    assert!(
        matches!(error, IqlebError::FidelityLoss { .. }),
        "{error:?}"
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
    assert_eq!(directory_entries(dir.path()), ["deck.pdf"]);
}

#[test]
fn a_cancelled_conversion_keeps_the_destination_and_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("deck.pdf");
    std::fs::write(&output, b"previous").unwrap();
    let input = render_deck("multi-slide");
    let before = std::fs::read(&input).unwrap();
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = convert_with_cancellation(&input, &output, &pdf_options(), &cancellation, |_| {})
        .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
    assert_eq!(std::fs::read(&input).unwrap(), before);
    assert_eq!(directory_entries(dir.path()), ["deck.pdf"]);
}

#[test]
fn a_damaged_deck_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("broken.pptx");
    std::fs::write(&input, b"PK\x03\x04 not really a package").unwrap();
    let output = dir.path().join("broken.pdf");
    let error = iqleb_core::convert(&input, &output, &pdf_options(), |_| {}).unwrap_err();
    assert!(
        matches!(error, IqlebError::DocumentRefused { .. }),
        "{error:?}"
    );
    assert_eq!(directory_entries(dir.path()), ["broken.pptx"]);
}

#[test]
fn an_encrypted_deck_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("locked.pptx");
    let mut bytes = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    bytes.resize(2048, 0);
    std::fs::write(&input, bytes).unwrap();
    let error = iqleb_core::convert(
        &input,
        &dir.path().join("locked.pdf"),
        &pdf_options(),
        |_| {},
    )
    .unwrap_err();
    match error {
        IqlebError::DocumentRefused { code, .. } => assert_eq!(code, "encrypted"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_existing_destination_is_kept_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("deck.pdf");
    std::fs::write(&output, b"previous").unwrap();
    let error = convert_on_existing(
        &render_deck("multi-slide"),
        &output,
        &pdf_options(),
        OnExisting::Preserve,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(error, IqlebError::WriteFailed { .. }), "{error:?}");
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
    assert_eq!(directory_entries(dir.path()), ["deck.pdf"]);
}

#[test]
fn a_deck_cannot_be_written_back_over_itself() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("deck.pdf.pptx");
    std::fs::copy(render_deck("multi-slide"), &input).unwrap();
    let before = std::fs::read(&input).unwrap();
    let error = iqleb_core::convert(&input, &input, &pdf_options(), |_| {}).unwrap_err();
    assert!(
        matches!(error, IqlebError::OutputIsInput { .. }),
        "{error:?}"
    );
    assert_eq!(std::fs::read(&input).unwrap(), before);
}

#[test]
fn only_pdf_is_offered_for_a_deck() {
    let dir = tempfile::tempdir().unwrap();
    let options = options_for(iqleb_core::OutputFormat::Docx);
    let error = iqleb_core::convert(
        &render_deck("multi-slide"),
        &dir.path().join("deck.docx"),
        &options,
        |_| {},
    )
    .unwrap_err();
    assert!(
        matches!(error, IqlebError::UnsupportedConversion { .. }),
        "{error:?}"
    );
}

#[test]
fn a_page_size_or_margin_is_refused_for_a_deck() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("deck.pdf");
    for pdf in [
        iqleb_core::PdfPageOptions::new(iqleb_core::PdfPageSize::A4, 0).unwrap(),
        iqleb_core::PdfPageOptions::new(iqleb_core::PdfPageSize::Original, 5).unwrap(),
    ] {
        let options = ConvertOptions {
            pdf,
            ..pdf_options()
        };
        let error = iqleb_core::convert(&render_deck("multi-slide"), &output, &options, |_| {})
            .unwrap_err();
        assert!(matches!(error, IqlebError::WriteFailed { .. }), "{error:?}");
        assert!(!output.exists());
    }
}
