use super::png_chunk;
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};
use std::path::Path;

fn to_jpeg(input: &Path) -> (Vec<String>, Vec<u8>) {
    let output = input.with_extension("jpg");
    let report = convert(input, &output, &options_for(OutputFormat::Jpeg), |_| {})
        .expect("a transparent image converts to JPEG");
    let (_, _, rgba) = iqleb_image::decode_from_path(&output)
        .expect("decode")
        .to_rgba8();
    (report.notes, rgba)
}

fn assert_flattening_noted(notes: &[String]) {
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("Flattened transparency"), "{notes:?}");
}

#[test]
fn transparency_is_flattened_onto_white_for_jpeg_and_noted() {
    let dir = tempfile::tempdir().unwrap();
    let logo = dir.path().join("logo.png");
    image::RgbaImage::from_fn(64, 24, |x, y| {
        let bar = (8..56).contains(&x) && (8..16).contains(&y);
        image::Rgba(if bar { [0, 0, 0, 255] } else { [0, 0, 0, 0] })
    })
    .save(&logo)
    .unwrap();
    let badge = dir.path().join("badge.png");
    image::RgbaImage::from_fn(24, 24, |x, y| {
        let centre = (8..16).contains(&x) && (8..16).contains(&y);
        image::Rgba(if centre {
            [0, 128, 0, 255]
        } else {
            [255, 0, 0, 0]
        })
    })
    .save(&badge)
    .unwrap();

    let (notes, rgba) = to_jpeg(&logo);
    assert!(rgba[..3].iter().all(|&c| c > 200), "{:?}", &rgba[..4]);
    let bar = (12 * 64 + 32) * 4;
    assert!(
        rgba[bar..bar + 3].iter().all(|&c| c < 60),
        "{:?}",
        &rgba[bar..bar + 4]
    );
    assert_flattening_noted(&notes);

    let (notes, rgba) = to_jpeg(&badge);
    assert!(
        rgba.chunks(4)
            .all(|px| u16::from(px[0]) < u16::from(px[1].max(px[2])) + 40),
        "the transparent red must not show through"
    );
    assert_flattening_noted(&notes);
}

#[test]
fn grey_alpha_is_flattened_onto_white_for_jpeg_and_noted() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("grey.png");
    image::GrayAlphaImage::from_fn(16, 8, |x, _| image::LumaA([0, if x < 8 { 0 } else { 128 }]))
        .save(&input)
        .unwrap();

    let (notes, rgba) = to_jpeg(&input);
    assert!(rgba[0] > 250, "{:?}", &rgba[..4]);
    assert!(rgba[60].abs_diff(127) <= 4, "{:?}", &rgba[60..64]);
    assert_flattening_noted(&notes);
}

fn to_gif(input: &Path) -> (Vec<String>, Vec<u8>) {
    let output = input.with_extension("gif");
    let report = convert(input, &output, &options_for(OutputFormat::Gif), |_| {})
        .expect("a transparent image converts to GIF");
    let (_, _, rgba) = iqleb_image::decode_from_path(&output)
        .expect("decode")
        .to_rgba8();
    (report.notes, rgba)
}

#[test]
fn faint_alpha_is_blended_onto_white_for_gif_and_noted() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("faint.png");
    image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 1]))
        .save(&input)
        .unwrap();

    let (notes, rgba) = to_gif(&input);
    assert_eq!(rgba, [254, 254, 254, 255]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("Flattened partial transparency"),
        "{notes:?}"
    );
}

#[test]
fn shadowed_logo_keeps_clear_pixels_transparent_and_softens_the_shadow_for_gif() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("logo.png");
    image::RgbaImage::from_fn(32, 16, |x, y| match (x, y) {
        (0, 0) => image::Rgba([9, 9, 9, 0]),
        (1, 0) => image::Rgba([0, 0, 0, 90]),
        (2, 0) => image::Rgba([30, 90, 200, 255]),
        _ => image::Rgba([0, 0, 0, 0]),
    })
    .save(&input)
    .unwrap();

    let (notes, rgba) = to_gif(&input);
    assert_eq!(rgba[3], 0, "alpha 0 stays transparent");
    assert_eq!(&rgba[4..8], &[165, 165, 165, 255], "{:?}", &rgba[4..8]);
    assert_eq!(&rgba[8..12], &[30, 90, 200, 255], "{:?}", &rgba[8..12]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("Flattened partial transparency"),
        "{notes:?}"
    );
}

#[test]
fn binary_transparency_to_gif_gets_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("binary.png");
    image::RgbaImage::from_fn(8, 8, |x, _| {
        image::Rgba([200, 0, 0, if x < 4 { 0 } else { 255 }])
    })
    .save(&input)
    .unwrap();

    let (notes, rgba) = to_gif(&input);
    assert_eq!(rgba[3], 0);
    assert_eq!(&rgba[16..20], &[200, 0, 0, 255]);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn transparency_survives_non_jpeg_targets_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("clear.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 0]))
        .save(&input)
        .unwrap();

    for (to, name) in [
        (OutputFormat::Png, "out.png"),
        (OutputFormat::Tiff, "out.tiff"),
        (OutputFormat::Webp, "out.webp"),
    ] {
        let output = dir.path().join(name);
        let report = convert(&input, &output, &options_for(to), |_| {}).unwrap();
        assert!(report.notes.is_empty(), "{to:?}: {:?}", report.notes);
        let (_, _, rgba) = iqleb_image::decode_from_path(&output).unwrap().to_rgba8();
        assert_eq!(rgba[3], 0, "{to:?} keeps the alpha");
    }
}

fn grey_png_with_trns_key(dir: &Path) -> std::path::PathBuf {
    let mut bytes = Vec::new();
    image::GrayImage::from_raw(2, 1, vec![0, 200])
        .unwrap()
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes.splice(33..33, png_chunk(b"tRNS", &[0, 0]));
    let path = dir.join("keyed.png");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn grey_alpha_transparency_survives_bmp_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let la8 = dir.path().join("la8.png");
    image::GrayAlphaImage::from_raw(2, 1, vec![0, 0, 200, 255])
        .unwrap()
        .save(&la8)
        .unwrap();
    let la16 = dir.path().join("la16.png");
    image::ImageBuffer::<image::LumaA<u16>, _>::from_raw(2, 1, vec![0u16, 0, 50000, 65535])
        .unwrap()
        .save(&la16)
        .unwrap();
    let keyed = grey_png_with_trns_key(dir.path());

    for input in [la8, la16, keyed] {
        let output = dir.path().join("out.bmp");
        let report = convert(&input, &output, &options_for(OutputFormat::Bmp), |_| {}).unwrap();
        assert!(report.notes.is_empty(), "{input:?}: {:?}", report.notes);
        let (_, _, rgba) = iqleb_image::decode_from_path(&output).unwrap().to_rgba8();
        assert_eq!(rgba[3], 0, "{input:?} keeps alpha 0 at the clear pixel");
        assert_eq!(rgba[7], 255, "{input:?} keeps the opaque pixel");
    }
}
