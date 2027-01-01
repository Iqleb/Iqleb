use crate::common::error_fields::{field, tag};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use iqleb_core::{
    convert, convert_images_to_icon, convert_images_to_pdf, ConversionCancellation, ConvertOptions,
    ImageOptions, IqlebError, OnExisting, OutputFormat,
};
use std::io::Cursor;
use std::path::{Path, PathBuf};

fn png(dir: &Path, name: &str, side: u32) -> PathBuf {
    let image = RgbImage::from_fn(side, side, |x, y| Rgb([x as u8, y as u8, 7]));
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn options(to: OutputFormat, image: ImageOptions) -> ConvertOptions {
    ConvertOptions {
        to,
        image,
        ..Default::default()
    }
}

fn icon(inputs: &[PathBuf], dir: &Path, options: &ConvertOptions) -> IqlebError {
    convert_images_to_icon(
        inputs,
        &dir.join("o.ico"),
        options,
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .expect_err("must be refused")
}

fn pdf(inputs: &[PathBuf], dir: &Path, options: &ConvertOptions) -> IqlebError {
    convert_images_to_pdf(
        inputs,
        &dir.join("o.pdf"),
        options,
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .expect_err("must be refused")
}

fn assert_ours(error: &IqlebError) {
    assert_eq!(tag(error).as_deref(), Some("image-refused"), "{error}");
    assert_ne!(
        field(error, "expectedTag").as_deref(),
        Some("foreign"),
        "{error}"
    );
}

#[test]
fn image_option_and_size_refusals_are_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let small = png(dir.path(), "a.png", 16);
    let large = png(dir.path(), "b.png", 300);
    let ico = options(OutputFormat::Ico, ImageOptions::default());
    let verified = ImageOptions::default().with_verify(true);
    let sized = ImageOptions::default().with_max_bytes(Some(1_000)).unwrap();

    assert_ours(&icon(&[], dir.path(), &ico));
    assert_ours(&icon(
        std::slice::from_ref(&small),
        dir.path(),
        &options(OutputFormat::Ico, verified),
    ));
    assert_ours(&icon(
        std::slice::from_ref(&small),
        dir.path(),
        &options(OutputFormat::Ico, sized),
    ));
    assert_ours(&icon(std::slice::from_ref(&large), dir.path(), &ico));
    assert_ours(&icon(&[small.clone(), small.clone()], dir.path(), &ico));

    let pdf_default = options(OutputFormat::Pdf, ImageOptions::default());
    assert_ours(&pdf(&[], dir.path(), &pdf_default));
    assert_ours(&pdf(
        std::slice::from_ref(&small),
        dir.path(),
        &options(OutputFormat::Pdf, verified),
    ));
    assert_ours(&pdf(
        std::slice::from_ref(&small),
        dir.path(),
        &options(OutputFormat::Pdf, sized),
    ));
}

#[test]
fn a_maximum_size_for_non_jpeg_image_output_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let small = png(dir.path(), "a.png", 16);
    let sized = ImageOptions::default().with_max_bytes(Some(1_000)).unwrap();
    let error = convert(
        &small,
        &dir.path().join("o.png"),
        &options(OutputFormat::Png, sized),
        |_| {},
    )
    .expect_err("must be refused");
    assert_ours(&error);
}
