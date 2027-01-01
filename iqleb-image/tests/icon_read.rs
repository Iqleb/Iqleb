#[path = "support/icon_fixtures.rs"]
mod fixtures;

use fixtures::*;
use iqleb_image::{
    decode_for_inspection, decode_frame, decode_frames, decode_from_path, frame_count,
    frame_layouts, inspect_summary, read_header_from_path, ColorType, ImageError,
};

fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn diagonal(x: u32, y: u32) -> bool {
    x == y || x + 1 == y
}

type Expected = (u32, u32, ColorType, Vec<Rgba>);

fn mixed_ico() -> (Vec<u8>, Vec<Expected>) {
    let alpha16 = gradient(16, 16);
    let alpha32 = gradient(32, 32);
    let colours48 = pixels(48, 48, |x, y| [(x * 5) as u8, (y * 5) as u8, 90, 255]);
    let masked48: Vec<Rgba> = pixels(48, 48, |x, y| {
        let [r, g, b, _] = colours48[(y * 48 + x) as usize];
        [r, g, b, if diagonal(x, y) { 0 } else { 255 }]
    });
    let palette = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [10, 20, 30]];
    let indexed: Vec<Rgba> = pixels(8, 8, |x, y| {
        let [r, g, b] = palette[((x + y) % 4) as usize];
        [r, g, b, 255]
    });
    let bytes = ico(&[
        png(16, 16, &alpha16),
        dib32(32, 32, &alpha32, None),
        dib24(48, 48, &colours48, mask_rows(48, 48, diagonal)),
        dib8(8, 8, &palette, |x, y| ((x + y) % 4) as u8),
    ]);
    let expected = vec![
        (16, 16, ColorType::Rgba8, alpha16),
        (32, 32, ColorType::Rgba8, alpha32),
        (48, 48, ColorType::Rgba8, masked48),
        (8, 8, ColorType::Rgb8, indexed),
    ];
    (bytes, expected)
}

#[test]
fn a_multi_size_ico_fans_out_every_entry_with_exact_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, expected) = mixed_ico();
    let path = write(&dir, "app.ico", &bytes);
    assert_eq!(frame_count(&path).unwrap(), 4);
    for (index, (width, height, color, samples)) in expected.iter().enumerate() {
        let image = decode_frame(&path, index).unwrap();
        assert_eq!(
            (image.width(), image.height()),
            (*width, *height),
            "{index}"
        );
        assert_eq!(image.color_type(), *color, "{index}");
        assert_eq!(image.to_rgba8().2, flat(samples), "entry {index}");
    }
    let mut seen = Vec::new();
    decode_frames(&path, |frame| {
        seen.push(frame.unwrap().to_rgba8().2);
        true
    })
    .unwrap();
    let wanted: Vec<Vec<u8>> = expected.iter().map(|entry| flat(&entry.3)).collect();
    assert_eq!(seen, wanted);
}

#[test]
fn the_first_ico_entry_is_what_a_plain_decode_header_and_summary_report() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, expected) = mixed_ico();
    let path = write(&dir, "app.ico", &bytes);
    let first = decode_from_path(&path).unwrap();
    assert_eq!(first.to_rgba8().2, flat(&expected[0].3));
    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (16, 16));
    let summary = inspect_summary(&path, Some(2)).unwrap();
    assert_eq!((summary.width, summary.height, summary.frames), (48, 48, 4));
    assert_eq!(decode_for_inspection(&path, Some(3)).unwrap().width(), 8);
    let layouts = frame_layouts(&path).unwrap();
    assert_eq!(
        layouts
            .iter()
            .map(|l| (l.width, l.height))
            .collect::<Vec<_>>(),
        vec![(16, 16), (32, 32), (48, 48), (8, 8)]
    );
}

#[test]
fn a_one_bit_ico_entry_reads_as_black_and_white() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "mono.ico", &ico(&[dib1(16, 4, |x, _| x % 2 == 0)]));
    let image = decode_frame(&path, 0).unwrap();
    assert_eq!(image.color_type(), ColorType::Rgb8);
    let (_, _, rgba) = image.to_rgba8();
    assert_eq!(&rgba[..8], &[255, 255, 255, 255, 0, 0, 0, 255]);
}

#[test]
fn a_32_bit_entry_with_an_empty_alpha_channel_takes_its_transparency_from_the_and_mask() {
    let dir = tempfile::tempdir().unwrap();
    let opaque_zero: Vec<Rgba> = pixels(8, 8, |x, y| [x as u8 * 30, y as u8 * 30, 7, 0]);
    let path = write(
        &dir,
        "old.ico",
        &ico(&[dib32(8, 8, &opaque_zero, Some(mask_rows(8, 8, diagonal)))]),
    );
    let (_, _, rgba) = decode_frame(&path, 0).unwrap().to_rgba8();
    for y in 0..8u32 {
        for x in 0..8u32 {
            let at = ((y * 8 + x) * 4) as usize;
            assert_eq!(
                rgba[at + 3],
                if diagonal(x, y) { 0 } else { 255 },
                "{x},{y}"
            );
            assert_eq!(rgba[at], x as u8 * 30);
        }
    }
}

#[test]
fn an_ico_entry_number_past_the_end_is_out_of_range() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, _) = mixed_ico();
    let path = write(&dir, "app.ico", &bytes);
    assert!(matches!(
        decode_frame(&path, 4),
        Err(ImageError::FrameOutOfRange {
            index: 4,
            count: 4,
            ..
        })
    ));
}

fn retina_icns() -> (Vec<u8>, Vec<(u32, Vec<Rgba>)>) {
    let small = gradient(16, 16);
    let at_2x = gradient(32, 32);
    let large = gradient(128, 128);
    let legacy: Vec<Rgba> = pixels(16, 16, |x, y| {
        [
            (x * 9) as u8,
            (y * 9) as u8,
            200,
            if x < 4 { 0 } else { 255 },
        ]
    });
    let bytes = icns(&[
        (b"TOC ", vec![0; 16]),
        (b"icp4", png(16, 16, &small)),
        (b"ic11", png(32, 32, &at_2x)),
        (b"ic07", png(128, 128, &large)),
        (b"is32", legacy_planes(&legacy, &[])),
        (b"s8mk", alpha_plane(&legacy)),
        (b"info", vec![1, 2, 3]),
    ]);
    (
        bytes,
        vec![(16, small), (32, at_2x), (128, large), (16, legacy)],
    )
}

#[test]
fn a_retina_icns_fans_out_png_and_legacy_entries_with_exact_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, expected) = retina_icns();
    let path = write(&dir, "app.icns", &bytes);
    assert_eq!(frame_count(&path).unwrap(), 4);
    for (index, (side, samples)) in expected.iter().enumerate() {
        let image = decode_frame(&path, index).unwrap();
        assert_eq!((image.width(), image.height()), (*side, *side), "{index}");
        assert_eq!(image.to_rgba8().2, flat(samples), "entry {index}");
    }
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!((summary.width, summary.frames), (16, 4));
}

#[test]
fn a_legacy_entry_without_a_mask_is_opaque_rgb() {
    let dir = tempfile::tempdir().unwrap();
    let samples = gradient(32, 32);
    let path = write(
        &dir,
        "plain.icns",
        &icns(&[(b"il32", legacy_planes(&samples, &[]))]),
    );
    let image = decode_frame(&path, 0).unwrap();
    assert_eq!(image.color_type(), ColorType::Rgb8);
    let (_, _, rgba) = image.to_rgba8();
    assert_eq!(&rgba[..3], &samples[0][..3]);
    assert!(rgba.chunks(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn the_128_pixel_legacy_entry_skips_its_four_byte_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let samples = gradient(128, 128);
    let path = write(
        &dir,
        "big.icns",
        &icns(&[
            (b"it32", legacy_planes(&samples, &[0; 4])),
            (b"t8mk", alpha_plane(&samples)),
        ]),
    );
    assert_eq!(decode_frame(&path, 0).unwrap().to_rgba8().2, flat(&samples));
}
