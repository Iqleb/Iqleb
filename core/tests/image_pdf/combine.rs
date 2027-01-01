use std::path::{Path, PathBuf};

use iqleb_core::{convert_images_to_pdf, ConversionCancellation, ConvertOptions, OnExisting};

use super::support::images::*;
use super::support::pdf_reader::*;
use super::support::*;

#[test]
fn combined_inputs_become_pages_in_the_order_given() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [
        write(
            dir.path(),
            "c.bmp",
            &encoded(&gradient(3, 1), image::ImageFormat::Bmp),
        ),
        write(
            dir.path(),
            "a.png",
            &encoded(&gradient(1, 1), image::ImageFormat::Png),
        ),
        write(
            dir.path(),
            "b.jpg",
            &encoded(&gradient(2, 1), image::ImageFormat::Jpeg),
        ),
    ];
    let output = dir.path().join("album.pdf");
    let mut seen = Vec::new();
    let report = convert_images_to_pdf(
        &inputs,
        &output,
        &pdf_options(),
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |progress| seen.push(progress.bytes_read.unwrap()),
    )
    .unwrap();
    let total: u64 = inputs
        .iter()
        .map(|input| std::fs::metadata(input).unwrap().len())
        .sum();
    assert_eq!(report.input_bytes, total);
    assert_eq!(seen.first(), Some(&0));
    assert_eq!(seen.last(), Some(&total));
    assert!(seen.windows(2).all(|pair| pair[0] <= pair[1]));
    let pdf = Parsed::read(&output);
    let widths: Vec<String> = pdf
        .pages()
        .iter()
        .map(|page| token(&pdf.dictionary(page.image), "/Width").to_string())
        .collect();
    assert_eq!(widths, ["3", "1", "2"]);
}

#[test]
fn inputs_and_outputs_pdf_cannot_take_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let png = write(
        dir.path(),
        "a.png",
        &encoded(&gradient(2, 2), image::ImageFormat::Png),
    );
    let psv = write(dir.path(), "a.psv", b"a\n1\n");
    let cancellation = ConversionCancellation::new();
    let combine = |inputs: &[PathBuf], output: &Path, options: &ConvertOptions| {
        convert_images_to_pdf(
            inputs,
            output,
            options,
            OnExisting::Replace,
            &cancellation,
            |_| {},
        )
        .unwrap_err()
        .kind()
    };
    let output = dir.path().join("out.pdf");
    assert_eq!(
        combine(&[png.clone(), psv.clone()], &output, &pdf_options()),
        "unsupported-conversion"
    );
    assert_eq!(
        iqleb_core::convert(&psv, &output, &pdf_options(), |_| {})
            .unwrap_err()
            .kind(),
        "unsupported-conversion"
    );
    assert_eq!(combine(&[], &output, &pdf_options()), "write-failed");
    assert_eq!(
        combine(
            std::slice::from_ref(&png),
            &dir.path().join("out.pdf.gz"),
            &pdf_options()
        ),
        "unsupported-compressed-output"
    );
    let sized = ConvertOptions {
        image: iqleb_core::ImageOptions::default()
            .with_max_bytes(Some(1_000))
            .unwrap(),
        ..pdf_options()
    };
    assert_eq!(
        combine(std::slice::from_ref(&png), &output, &sized),
        "write-failed"
    );
    let verified = ConvertOptions {
        image: iqleb_core::ImageOptions::default().with_verify(true),
        ..pdf_options()
    };
    assert_eq!(
        combine(std::slice::from_ref(&png), &output, &verified),
        "write-failed"
    );
    assert_eq!(
        combine(
            std::slice::from_ref(&png),
            &png.with_extension("png"),
            &pdf_options()
        ),
        "output-is-input"
    );
    assert!(!output.exists());
}
