use image::{DynamicImage, ExtendedColorType, ImageEncoder};
use iqleb_core::{ConvertOptions, NoteKind};

use super::support::images::*;
use super::support::pdf_reader::*;
use super::support::*;
use crate::images::icc_fixtures;

#[test]
fn a_baseline_jpeg_is_embedded_byte_for_byte_without_its_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = encoded(&gradient(6, 4), image::ImageFormat::Jpeg);
    let tagged = icc_fixtures::with_exif(&jpeg);
    let mut commented = tagged[..2].to_vec();
    commented.extend([0xFF, 0xFE, 0, 9]);
    commented.extend(b"private");
    commented.extend(&tagged[2..]);
    let input = write(dir.path(), "photo.jpg", &commented);
    let output = dir.path().join("photo.pdf");
    convert_to_pdf(&input, &output, &pdf_options());

    let pdf = Parsed::read(&output);
    let page = &pdf.pages()[0];
    let xobject = pdf.dictionary(page.image);
    assert!(xobject.contains("/Filter /DCTDecode"));
    assert!(xobject.contains("/Width 6 /Height 4 "));
    assert_eq!(pdf.stream(page.image), jpeg);
    assert!(find(&pdf.bytes, b"Exif").is_none());
    assert!(find(&pdf.bytes, b"private").is_none());

    let (width, height) = (4.0 * 0.75, 6.0 * 0.75);
    close(&page.media, &[0.0, 0.0, width, height]);
    close(&page.matrix, &[0.0, -height, width, 0.0, 0.0, height]);
}

#[test]
fn a_multi_scan_sequential_jpeg_is_embedded_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = crate::images::multi_scan_fixtures::subsampled();
    let input = write(dir.path(), "scans.jpg", &jpeg);
    let output = dir.path().join("scans.pdf");
    convert_to_pdf(&input, &output, &pdf_options());

    let pdf = Parsed::read(&output);
    let xobject = pdf.dictionary(pdf.pages()[0].image);
    assert!(xobject.contains("/Filter /DCTDecode"));
    assert_eq!(pdf.stream(pdf.pages()[0].image), jpeg);
}

#[test]
fn transparency_travels_as_a_soft_mask_only_when_some_pixel_uses_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut pixels = vec![10, 20, 30, 255, 40, 50, 60, 255];
    let opaque = write(
        dir.path(),
        "opaque.png",
        &encoded(
            &DynamicImage::ImageRgba8(image::RgbaImage::from_raw(2, 1, pixels.clone()).unwrap()),
            image::ImageFormat::Png,
        ),
    );
    pixels[7] = 0;
    let clear = write(
        dir.path(),
        "clear.png",
        &encoded(
            &DynamicImage::ImageRgba8(image::RgbaImage::from_raw(2, 1, pixels).unwrap()),
            image::ImageFormat::Png,
        ),
    );
    let output = dir.path().join("out.pdf");
    convert_to_pdf(&opaque, &output, &pdf_options());
    let pdf = Parsed::read(&output);
    let image = pdf.pages()[0].image;
    assert!(!pdf.dictionary(image).contains("/SMask"));
    assert_eq!(pdf.stream(image), [10, 20, 30, 40, 50, 60]);

    convert_to_pdf(&clear, &output, &pdf_options());
    let pdf = Parsed::read(&output);
    let image = pdf.dictionary(pdf.pages()[0].image);
    let mask = reference(&image, "/SMask");
    assert!(pdf.dictionary(mask).contains("/ColorSpace /DeviceGray"));
    assert_eq!(pdf.stream(mask), [255, 0]);
}

#[test]
fn sixteen_bit_gray_keeps_its_depth() {
    let dir = tempfile::tempdir().unwrap();
    let gray =
        image::ImageBuffer::<image::Luma<u16>, _>::from_raw(2, 1, vec![0x0102, 0xA0B0]).unwrap();
    let input = write(
        dir.path(),
        "deep.png",
        &encoded(&DynamicImage::ImageLuma16(gray), image::ImageFormat::Png),
    );
    let output = dir.path().join("deep.pdf");
    convert_to_pdf(&input, &output, &pdf_options());
    let pdf = Parsed::read(&output);
    let image = pdf.pages()[0].image;
    let xobject = pdf.dictionary(image);
    assert!(xobject.contains("/ColorSpace /DeviceGray /BitsPerComponent 16"));
    assert_eq!(pdf.stream(image), [0x01, 0x02, 0xA0, 0xB0]);
}

#[test]
fn a_matching_colour_profile_is_embedded_and_a_mismatched_one_is_noted() {
    let dir = tempfile::tempdir().unwrap();
    let profile = icc_fixtures::rgb_profile();
    let output = dir.path().join("out.pdf");
    for (name, bytes) in [
        (
            "tagged.png",
            icc_fixtures::tagged_png(ExtendedColorType::Rgb8, &profile),
        ),
        ("tagged.jpg", icc_fixtures::tagged_jpeg(&profile)),
    ] {
        let input = write(dir.path(), name, &bytes);
        let report = convert_to_pdf(&input, &output, &pdf_options());
        assert!(report.notes.is_empty(), "{name}");
        let pdf = Parsed::read(&output);
        let xobject = pdf.dictionary(pdf.pages()[0].image);
        let icc = reference(&xobject, "/ICCBased");
        assert!(pdf.dictionary(icc).contains("/N 3 /Alternate /DeviceRGB"));
        assert_eq!(pdf.stream(icc), profile, "{name}");
    }

    let gray_profile = icc_fixtures::gray_profile();
    let mut out = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder.set_icc_profile(gray_profile).unwrap();
    encoder
        .write_image(&[1, 2, 3, 4, 5, 6], 2, 1, ExtendedColorType::Rgb8)
        .unwrap();
    let input = write(dir.path(), "mismatch.png", &out);
    let report = convert_to_pdf(&input, &output, &pdf_options());
    assert_eq!(report.note_details[0].kind, NoteKind::ColorProfileDropped);
    let pdf = Parsed::read(&output);
    assert!(!pdf.dictionary(pdf.pages()[0].image).contains("/ICCBased"));
}

#[test]
fn floating_point_pixels_reduce_to_sixteen_bits_but_are_refused_when_lossless() {
    let dir = tempfile::tempdir().unwrap();
    let float = DynamicImage::ImageRgb32F(
        image::ImageBuffer::from_raw(1, 1, vec![0.0f32, 0.5, 1.0]).unwrap(),
    );
    let input = write(
        dir.path(),
        "float.tif",
        &encoded(&float, image::ImageFormat::Tiff),
    );
    let output = dir.path().join("float.pdf");
    convert_to_pdf(&input, &output, &pdf_options());
    let pdf = Parsed::read(&output);
    let image = pdf.pages()[0].image;
    assert!(pdf.dictionary(image).contains("/BitsPerComponent 16"));
    assert_eq!(pdf.stream(image).len(), 6);

    let lossless = ConvertOptions {
        image: iqleb_core::ImageOptions::default().with_lossless(true),
        ..pdf_options()
    };
    std::fs::remove_file(&output).unwrap();
    let error = iqleb_core::convert(&input, &output, &lossless, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "no-lossless-mode");
    assert!(!output.exists());
}
