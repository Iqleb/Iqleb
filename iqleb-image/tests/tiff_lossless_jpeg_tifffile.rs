use std::path::PathBuf;

use iqleb_image::{
    decode_frames, decode_from_memory, decode_from_path, inspect_summary, ColorType, DecodedImage,
    EncodeFormat, ImageError, ImageOptions,
};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/support/tifffile_lossless_jpeg")
        .join(name)
}

fn written_by_tifffile(count: usize, modulus: u32) -> Vec<u16> {
    (0..count as u32)
        .map(|index| (index * 7 % modulus) as u16)
        .collect()
}

fn samples(image: &DecodedImage) -> Vec<u16> {
    let png =
        iqleb_image::encode_to_memory(EncodeFormat::Png, image, ImageOptions::default()).unwrap();
    match image::load_from_memory(&png).unwrap() {
        image::DynamicImage::ImageLuma8(pixels) => {
            pixels.into_raw().into_iter().map(u16::from).collect()
        }
        image::DynamicImage::ImageRgb8(pixels) => {
            pixels.into_raw().into_iter().map(u16::from).collect()
        }
        image::DynamicImage::ImageLuma16(pixels) => pixels.into_raw(),
        image::DynamicImage::ImageRgb16(pixels) => pixels.into_raw(),
        other => panic!("unexpected colour {:?}", other.color()),
    }
}

fn pages(name: &str) -> Vec<DecodedImage> {
    let mut decoded = Vec::new();
    decode_frames(&fixture(name), |page| {
        decoded.push(page.unwrap());
        true
    })
    .unwrap();
    decoded
}

fn assert_path_page(name: &str, color: ColorType, want: &[u16]) {
    let image = decode_from_path(&fixture(name)).unwrap();
    assert_eq!(image.color_type(), color, "{name}");
    assert_eq!(samples(&image), want, "{name}");
}

fn assert_first_page(name: &str, color: ColorType, want: &[u16]) {
    assert_path_page(name, color, want);
    let image = decode_from_memory(&std::fs::read(fixture(name)).unwrap()).unwrap();
    assert_eq!(image.color_type(), color, "{name}");
    assert_eq!(samples(&image), want, "{name}");
}

#[test]
fn the_issue_3699_grey_file_matches_tifffile() {
    let want: Vec<u16> = (0..32 * 31u32)
        .map(|index| (index * 3 % 251) as u16)
        .collect();
    assert_first_page("issue_3699_grey.tif", ColorType::L8, &want);
}

#[test]
fn the_issue_3699_grey_file_converts_to_every_image_target() {
    let image = decode_from_path(&fixture("issue_3699_grey.tif")).unwrap();
    for format in EncodeFormat::ALL
        .into_iter()
        .filter(|format| *format != EncodeFormat::Icns)
    {
        assert!(
            iqleb_image::encode_to_memory(format, &image, ImageOptions::default()).is_ok(),
            "{format:?}"
        );
    }
}

#[test]
fn grey_pages_in_every_layout_match_tifffile() {
    assert_first_page(
        "grey8_big_endian.tif",
        ColorType::L8,
        &written_by_tifffile(32 * 31, 251),
    );
    assert_path_page(
        "grey8_bigtiff.tif",
        ColorType::L8,
        &written_by_tifffile(32 * 31, 251),
    );
    assert_first_page(
        "grey12_strips.tif",
        ColorType::L16,
        &written_by_tifffile(30 * 29, 4096),
    );
    assert_first_page(
        "grey16.tif",
        ColorType::L16,
        &written_by_tifffile(20 * 19, 65521),
    );
}

#[test]
fn every_predictor_page_matches_tifffile() {
    let decoded = pages("predictors.tif");
    assert_eq!(decoded.len(), 7);
    for image in &decoded {
        assert_eq!(samples(image), written_by_tifffile(25 * 23, 251));
    }
}

#[test]
fn planar_rgb_matches_tifffile() {
    let want = written_by_tifffile(20 * 17 * 3, 251);
    assert_first_page("rgb8_planar.tif", ColorType::Rgb8, &want);
}

#[test]
fn rgb_tagged_ycbcr_by_tifffile_matches_tifffile() {
    assert_first_page(
        "rgb8.tif",
        ColorType::Rgb8,
        &written_by_tifffile(20 * 17 * 3, 251),
    );
    assert_first_page(
        "rgb8_tiled.tif",
        ColorType::Rgb8,
        &written_by_tifffile(32 * 48 * 3, 251),
    );
    assert_first_page(
        "rgb12.tif",
        ColorType::Rgb16,
        &written_by_tifffile(18 * 13 * 3, 4096),
    );
}

#[test]
fn a_second_rgb_page_matches_tifffile() {
    let decoded = pages("second_page.tif");
    assert_eq!(decoded.len(), 2);
    assert_eq!(samples(&decoded[0]), written_by_tifffile(16 * 15, 251));
    assert_eq!(decoded[1].color_type(), ColorType::Rgb8);
    assert_eq!(samples(&decoded[1]), written_by_tifffile(20 * 17 * 3, 251));
}

#[test]
fn an_rgb_page_tagged_ycbcr_inspects_as_rgb() {
    let summary = inspect_summary(&fixture("rgb12.tif"), None).unwrap();
    assert_eq!((summary.width, summary.height), (13, 18));
}

#[test]
fn a_planar_ycbcr_page_stays_refused_by_name() {
    let path = fixture("ycbcr8_planar.tif");
    let error = decode_from_path(&path).unwrap_err();
    assert!(
        matches!(error, ImageError::UnsupportedTiffPage { .. }),
        "{error}"
    );
    let memory = decode_from_memory(&std::fs::read(&path).unwrap()).unwrap_err();
    assert!(
        matches!(memory, ImageError::UnsupportedTiffPage { .. }),
        "{memory}"
    );
}

#[test]
fn a_lossless_cmyk_page_matches_the_same_samples_uncompressed() {
    let lossless = decode_from_path(&fixture("cmyk8.tif")).unwrap();
    let plain = decode_from_path(&fixture("cmyk8_uncompressed.tif")).unwrap();
    assert_eq!(lossless.color_type(), plain.color_type());
    assert_eq!(samples(&lossless), samples(&plain));
}

#[test]
fn a_lossless_palette_page_maps_through_its_colour_map() {
    let image = decode_from_path(&fixture("palette8.tif")).unwrap();
    let want: Vec<u16> = (0..20 * 17u32)
        .flat_map(|index| [(index * 21 % 251) as u16; 3])
        .collect();
    assert_eq!(samples(&image), want);
}
