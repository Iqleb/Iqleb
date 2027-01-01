use iqleb_core::{convert_images_to_pdf, convert_on_existing, ConversionCancellation, OnExisting};

use super::support::images::*;
use super::support::*;

#[test]
fn a_failed_combine_leaves_the_existing_output_and_no_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let good = write(
        dir.path(),
        "a.png",
        &encoded(&gradient(2, 2), image::ImageFormat::Png),
    );
    let broken = write(dir.path(), "b.png", b"\x89PNG\r\n\x1a\nnot really");
    let output = write(dir.path(), "out.pdf", b"previous");
    let error = convert_images_to_pdf(
        &[good, broken],
        &output,
        &pdf_options(),
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "invalid-data");
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn a_cancelled_conversion_never_publishes() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "a.png",
        &encoded(&gradient(64, 64), image::ImageFormat::Png),
    );
    let output = dir.path().join("out.pdf");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = convert_on_existing(
        &input,
        &output,
        &pdf_options(),
        OnExisting::Replace,
        &cancellation,
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert!(!output.exists());
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn preserving_an_existing_output_refuses_to_replace_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "a.png",
        &encoded(&gradient(2, 2), image::ImageFormat::Png),
    );
    let output = write(dir.path(), "a.pdf", b"keep me");
    let error = convert_on_existing(
        &input,
        &output,
        &pdf_options(),
        OnExisting::Preserve,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "write-failed");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert!(leftovers(dir.path()).is_empty());
}
