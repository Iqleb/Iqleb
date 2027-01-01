#[path = "support/declared_tiff.rs"]
#[allow(dead_code)]
mod declared_tiff;
#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

use std::path::PathBuf;

use declared_tiff::{declared_tiff, Declared};
use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use iqleb_image::{decode_from_memory, decode_from_path, ImageError, MAX_IMAGE_DIMENSION};
use tiff_fixtures::{build, variant_page, Page};

fn ycbcr_jpeg_bytes(width: u32, height: u32) -> Vec<u8> {
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|i| {
            if i % 2 == 0 {
                [200, 30, 30]
            } else {
                [30, 30, 200]
            }
        })
        .collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode(&pixels, width, height, ExtendedColorType::Rgb8)
        .unwrap();
    jpeg
}

fn uncompressed_ycbcr_tiff(extra_tags: &[(u16, &[u16])]) -> Vec<u8> {
    let mut tags = vec![
        (258, [8, 8, 8].as_slice()),
        (259, [1].as_slice()),
        (262, [6].as_slice()),
        (277, [3].as_slice()),
        (530, [1, 1].as_slice()),
    ];
    tags.extend_from_slice(extra_tags);
    let page = Page::new(16, 16, vec![128; 16 * 16 * 3], &tags);
    build(&[page]).0
}

fn assert_memory_matches_path_variant(bytes: &[u8], expected_variant: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.tif");
    std::fs::write(&path, bytes).unwrap();
    match decode_from_path(&path) {
        Err(ImageError::UnsupportedTiffPage { page, variant, .. }) => {
            assert_eq!(page, 1);
            assert_eq!(variant, expected_variant);
        }
        other => panic!("expected UnsupportedTiffPage from path, got {other:?}"),
    }
    match decode_from_memory(bytes) {
        Err(ImageError::UnsupportedTiffPage {
            path: source,
            page,
            variant,
        }) => {
            assert_eq!(source, "<input>");
            assert_eq!(page, 1);
            assert_eq!(variant, expected_variant);
        }
        other => panic!("expected UnsupportedTiffPage from memory, got {other:?}"),
    }
}

#[test]
fn uncompressed_ycbcr_tiff_from_memory_is_refused_as_unsupported_variant() {
    assert_memory_matches_path_variant(
        &uncompressed_ycbcr_tiff(&[]),
        "colour type YCbCr(8) is unsupported",
    );
    assert_memory_matches_path_variant(
        &uncompressed_ycbcr_tiff(&[(339, &[1, 1, 1])]),
        "Unhandled TIFF color type YCbCr(8) for 8 bits",
    );
}

#[test]
fn planar_ycbcr_fixture_from_memory_is_refused_as_unsupported_variant() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/support/tifffile_lossless_jpeg/ycbcr8_planar.tif");
    let bytes = std::fs::read(&path).unwrap();
    assert_memory_matches_path_variant(&bytes, "colour type YCbCr(8) is unsupported");
}

#[test]
fn other_unsupported_tiff_variants_from_memory_are_refused_by_name() {
    let cases = [
        (variant_page(6), "unknown photometric interpretation"),
        (variant_page(7), "colour type Gray(12) is unsupported"),
        (variant_page(8), "compression method Fax3 is unsupported"),
        (variant_page(9), "compression method Huffman is unsupported"),
    ];
    for (bytes, expected) in cases {
        assert_memory_matches_path_variant(&bytes, expected);
    }

    let tiled_planar = declared_tiff(
        &Declared {
            width: 16,
            height: 16,
            bits: 8,
            samples: 3,
            rows_per_strip: 16,
            byte_count: 256,
            tiled: true,
            planar: Some(2),
            ..Declared::default()
        },
        &vec![7; 256],
    );
    assert_memory_matches_path_variant(
        &tiled_planar,
        "tiles stored as separate planes are unsupported",
    );

    let tiled_planar_ycbcr = declared_tiff(
        &Declared {
            width: 16,
            height: 16,
            bits: 8,
            samples: 3,
            rows_per_strip: 16,
            byte_count: 256,
            photometric: Some(6),
            tiled: true,
            planar: Some(2),
            ..Declared::default()
        },
        &vec![7; 256],
    );
    assert_memory_matches_path_variant(
        &tiled_planar_ycbcr,
        "tiles stored as separate planes are unsupported",
    );

    let uint32_rgb = declared_tiff(
        &Declared {
            width: 4,
            height: 4,
            bits: 32,
            samples: 3,
            rows_per_strip: 4,
            byte_count: 4 * 4 * 3 * 4,
            ..Declared::default()
        },
        &[0; 4 * 4 * 3 * 4],
    );
    assert_memory_matches_path_variant(&uint32_rgb, "Unhandled TIFF sample format 1 for 32 bits");
}

#[test]
fn missing_photometric_matches_path_and_corrupt_colormap_stays_invalid_in_memory() {
    let no_photometric = declared_tiff(
        &Declared {
            width: 4,
            height: 4,
            bits: 8,
            samples: 1,
            rows_per_strip: 4,
            byte_count: 16,
            omit: vec![262],
            ..Declared::default()
        },
        &[0; 16],
    );
    assert_memory_matches_path_variant(&no_photometric, "unknown photometric interpretation");

    let bad_colormap = build(&[Page::new(
        2,
        2,
        vec![0, 1, 2, 3],
        &[(258, &[8]), (262, &[3]), (320, &[0; 12])],
    )])
    .0;
    assert!(
        matches!(
            decode_from_memory(&bad_colormap),
            Err(ImageError::InvalidImageData { format: "tiff", .. })
        ),
        "{:?}",
        decode_from_memory(&bad_colormap)
    );
}

#[test]
fn damaged_tiff_and_unusable_ycbcr_tags_from_memory_stay_invalid() {
    let valid_ycbcr = uncompressed_ycbcr_tiff(&[]);
    for cut in [4, 8, 16, 40] {
        assert!(
            matches!(
                decode_from_memory(&valid_ycbcr[..cut]),
                Err(ImageError::InvalidImageData { format, .. }) if format.eq_ignore_ascii_case("tiff")
            ),
            "ycbcr cut {cut}: {:?}",
            decode_from_memory(&valid_ycbcr[..cut])
        );
    }

    let valid_rgb = build(&[Page::new(
        16,
        16,
        vec![128; 16 * 16 * 3],
        &[(258, &[8, 8, 8]), (262, &[2]), (277, &[3])],
    )])
    .0;
    for cut in [4, 8, 16, valid_rgb.len() / 2, valid_rgb.len() - 1] {
        assert!(
            matches!(
                decode_from_memory(&valid_rgb[..cut]),
                Err(ImageError::InvalidImageData { format, .. }) if format.eq_ignore_ascii_case("tiff")
            ),
            "rgb cut {cut}: {:?}",
            decode_from_memory(&valid_rgb[..cut])
        );
    }

    let corrupt_lzw = build(&[Page::new(
        4,
        4,
        vec![0x80, 0xFF, 0xFF],
        &[(258, &[8]), (259, &[5]), (262, &[1])],
    )])
    .0;
    assert!(
        matches!(
            decode_from_memory(&corrupt_lzw),
            Err(ImageError::InvalidImageData { format: "tiff", .. })
        ),
        "{:?}",
        decode_from_memory(&corrupt_lzw)
    );

    let jpeg = ycbcr_jpeg_bytes(16, 16);
    for (tag, values) in [
        (
            532_u16,
            vec![128, 1, 128, 1, 128, 1, 255, 1, 128, 1, 255, 1],
        ),
        (532, vec![0, 0, 255, 1, 128, 1, 255, 1, 128, 1, 255, 1]),
        (529, vec![299, 0, 587, 1000, 114, 1000]),
        (529, vec![299, 1000, 0, 1000, 114, 1000]),
    ] {
        let bad_jpeg_ycbcr = build(&[Page::new(
            16,
            16,
            jpeg.clone(),
            &[(258, &[8, 8, 8]), (259, &[7]), (262, &[6]), (277, &[3])],
        )
        .rational(tag, &values)])
        .0;
        assert!(
            matches!(
                decode_from_memory(&bad_jpeg_ycbcr),
                Err(ImageError::InvalidImageData { format: "tiff", .. })
            ),
            "tag {tag} {values:?}: {:?}",
            decode_from_memory(&bad_jpeg_ycbcr)
        );
    }
}

#[test]
fn rule_15_refusal_discipline_and_trailing_bytes_and_non_tiff_variants() {
    let rgb = build(&[Page::new(
        2,
        2,
        vec![40, 80, 120, 40, 80, 120, 40, 80, 120, 40, 80, 120],
        &[(258, &[8, 8, 8]), (262, &[2]), (277, &[3])],
    )])
    .0;
    let mut rgb_trailing = rgb.clone();
    rgb_trailing.extend_from_slice(b"trailing bytes");
    assert_eq!(
        decode_from_memory(&rgb).unwrap().to_rgba8(),
        decode_from_memory(&rgb_trailing).unwrap().to_rgba8()
    );

    let jpeg_ycbcr = build(&[Page::new(
        16,
        16,
        ycbcr_jpeg_bytes(16, 16),
        &[(258, &[8, 8, 8]), (259, &[7]), (262, &[6]), (277, &[3])],
    )])
    .0;
    let mut jpeg_ycbcr_trailing = jpeg_ycbcr.clone();
    jpeg_ycbcr_trailing.extend_from_slice(b"trailing bytes");
    assert_eq!(
        decode_from_memory(&jpeg_ycbcr).unwrap().to_rgba8(),
        decode_from_memory(&jpeg_ycbcr_trailing).unwrap().to_rgba8()
    );

    let dir = tempfile::tempdir().unwrap();
    let sentence_name = dir.path().join("colour type YCbCr(8) is unsupported.tif");
    std::fs::write(&sentence_name, &rgb).unwrap();
    assert_eq!(
        decode_from_path(&sentence_name).unwrap().to_rgba8(),
        decode_from_memory(&rgb).unwrap().to_rgba8()
    );
    assert!(matches!(
        decode_from_path(&dir.path().join("missing.tif")),
        Err(ImageError::Read { .. })
    ));

    let wide_rgb = declared_tiff(
        &Declared {
            width: MAX_IMAGE_DIMENSION + 1,
            height: 1,
            bits: 8,
            samples: 3,
            rows_per_strip: 1,
            byte_count: 3,
            ..Declared::default()
        },
        &[128, 128, 128],
    );
    assert!(matches!(
        decode_from_memory(&wide_rgb),
        Err(ImageError::AxisTooLarge { .. })
    ));

    let huge_rgb = declared_tiff(
        &Declared {
            width: 30_000,
            height: 30_000,
            bits: 8,
            samples: 3,
            rows_per_strip: 30_000,
            byte_count: 3,
            ..Declared::default()
        },
        &[128, 128, 128],
    );
    assert!(matches!(
        decode_from_memory(&huge_rgb),
        Err(ImageError::NeedsMemory { .. })
    ));

    let arith_jpeg = vec![
        0xFF, 0xD8, 0xFF, 0xC9, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0, 0xFF, 0xDA, 0, 8, 1, 1, 0, 0,
        63, 0, 0x12, 0x34, 0xFF, 0xD9,
    ];
    assert!(matches!(
        decode_from_memory(&arith_jpeg),
        Err(ImageError::UnsupportedJpegVariant { .. })
    ));

    let corrupt_png = b"\x89PNG\r\n\x1a\nbad";
    assert!(matches!(
        decode_from_memory(corrupt_png),
        Err(ImageError::InvalidImageData { format: "png", .. })
    ));
}
