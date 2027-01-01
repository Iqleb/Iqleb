use crate::common::error_fields::tag;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, PdfPageOptions, PdfPageSize};
use std::path::{Path, PathBuf};

fn fixture(folder: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(folder)
        .join(name)
}

fn refused(input: &Path, options: &ConvertOptions, name: &str) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    convert(input, &dir.path().join(name), options, |_| {}).expect_err("must be refused")
}

#[test]
fn value_verification_for_a_deck_pdf_is_tagged_as_ours() {
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        verify_values: true,
        ..Default::default()
    };
    let error = refused(
        &fixture("deck-render/decks", "multi-slide.pptx"),
        &options,
        "o.pdf",
    );
    assert!(error
        .to_string()
        .contains("verification is not available for PDF output"));
    assert_eq!(tag(&error).as_deref(), Some("output-refused"), "{error}");
}

#[test]
fn a_page_size_or_margin_for_a_deck_is_tagged_as_ours() {
    for pdf in [
        PdfPageOptions::new(PdfPageSize::A4, 0).unwrap(),
        PdfPageOptions::new(PdfPageSize::Original, 5).unwrap(),
    ] {
        let options = ConvertOptions {
            to: OutputFormat::Pdf,
            pdf,
            ..Default::default()
        };
        let error = refused(
            &fixture("deck-render/decks", "multi-slide.pptx"),
            &options,
            "o.pdf",
        );
        assert!(error
            .to_string()
            .contains("each page is the size of its slide"));
        assert_eq!(tag(&error).as_deref(), Some("output-refused"), "{error}");
    }
}

#[test]
fn value_verification_for_a_pptx_output_is_tagged_as_ours() {
    let options = ConvertOptions {
        to: OutputFormat::Pptx,
        verify_values: true,
        ..Default::default()
    };
    let error = refused(&fixture("odp", "libreoffice-table.odp"), &options, "o.pptx");
    assert!(error
        .to_string()
        .contains("verification is not available for PPTX output"));
    assert_eq!(tag(&error).as_deref(), Some("output-refused"), "{error}");
}

#[test]
fn value_verification_for_a_table_pdf_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.csv");
    std::fs::write(&input, "a\n1\n").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        verify_values: true,
        ..Default::default()
    };
    let error = refused(&input, &options, "o.pdf");
    assert!(error
        .to_string()
        .contains("verification is not available for PDF output"));
    assert_eq!(tag(&error).as_deref(), Some("output-refused"), "{error}");
}
