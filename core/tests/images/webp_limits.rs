use super::{tiff_fixtures, write_tiff_fixture};
use crate::common::convert_to;
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};
use std::path::Path;

fn wide_png(dir: &Path, width: u32, height: u32) -> std::path::PathBuf {
    let image = iqleb_image::DecodedImage::from_rgba8(
        width,
        height,
        vec![200; width as usize * height as usize * 4],
    )
    .unwrap();
    let path = dir.join(format!("wide-{width}x{height}.png"));
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default()).unwrap();
    path
}

fn to_webp(
    input: &Path,
    output: &Path,
) -> Result<iqleb_core::ConvertReport, iqleb_core::IqlebError> {
    convert(input, output, &options_for(OutputFormat::Webp), |_| {})
}

#[test]

fn webp_output_wider_than_its_limit_is_refused_naming_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    for (width, height) in [(16_384, 1), (1, 16_384)] {
        let input = wide_png(dir.path(), width, height);
        let output = dir.path().join("out.webp");
        let message = to_webp(&input, &output).unwrap_err().to_string();
        assert!(message.contains("16,383"), "{message}");
        assert!(!message.contains("Failed while writing"), "{message}");
        assert!(!output.exists());
    }
}

#[test]

fn webp_output_at_its_limit_converts() {
    let dir = tempfile::tempdir().unwrap();
    for (width, height) in [(16_383, 1), (1, 16_383)] {
        let input = wide_png(dir.path(), width, height);
        let output = dir.path().join("out.webp");
        to_webp(&input, &output).unwrap();
        assert!(output.exists());
    }
}

fn palette_tiff_row(width: u32) -> Vec<u8> {
    let indices = (0..width).map(|x| x as u8).collect();
    let colours: Vec<u16> = (0..768).map(|i| (i as u16 % 256) * 257).collect();
    tiff_fixtures::build(&[tiff_fixtures::Page::new(
        width,
        1,
        indices,
        &[(258, &[8]), (262, &[3]), (320, &colours)],
    )])
    .0
}

#[test]
fn palette_and_packed_grey_tiffs_convert_to_webp_like_png() {
    let dir = tempfile::tempdir().unwrap();
    let grey2 = tiff_fixtures::Page::new(4, 1, vec![0b0001_1011], &[(258, &[2]), (262, &[1])]);
    let cases = [
        ("palette8", tiff_fixtures::variant_page(2)),
        ("palette4-oriented", tiff_fixtures::variant_page(3)),
        ("grey2", tiff_fixtures::build(&[grey2]).0),
    ];
    for (name, bytes) in cases {
        let input = write_tiff_fixture(dir.path(), &format!("{name}.tiff"), bytes);
        let png = convert_to(&input, OutputFormat::Png);
        let webp = dir.path().join(format!("{name}.webp"));
        to_webp(&input, &webp).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            iqleb_image::decode_from_path(&webp).unwrap().to_rgba8(),
            iqleb_image::decode_from_path(&png).unwrap().to_rgba8(),
            "{name}"
        );
    }
}

#[test]
fn webp_size_limit_applies_to_palette_tiffs() {
    let dir = tempfile::tempdir().unwrap();
    let wide = write_tiff_fixture(dir.path(), "wide.tiff", palette_tiff_row(16_384));
    let output = dir.path().join("wide.webp");
    let message = to_webp(&wide, &output).unwrap_err().to_string();
    assert!(message.contains("16,383"), "{message}");
    assert!(!output.exists());
    let fits = write_tiff_fixture(dir.path(), "fits.tiff", palette_tiff_row(16_383));
    to_webp(&fits, &dir.path().join("fits.webp")).unwrap();
}
