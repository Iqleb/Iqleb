use super::*;

#[test]
fn lossless_formats_round_trip_exactly() {
    let source = test_image();
    let (w, h, expected) = rgba(&source);
    for format in [
        EncodeFormat::Png,
        EncodeFormat::Bmp,
        EncodeFormat::Tiff,
        EncodeFormat::Webp,
    ] {
        let decoded = encode_decode(format, &source, ImageOptions::default());
        assert_eq!(rgba(&decoded), (w, h, expected.clone()), "{format:?}");
    }
}

#[test]
fn lossless_is_rejected_for_jpeg_and_gif() {
    let cases = [
        (
            EncodeFormat::Jpeg,
            "JPEG",
            "its compression is lossy by design — choose PNG, BMP, TIFF or WebP for lossless \
             output.",
        ),
        (
            EncodeFormat::Gif,
            "GIF",
            "it is palette-quantized by design — choose PNG, BMP, TIFF or WebP for lossless \
             output.",
        ),
    ];
    for (format, label, why) in cases {
        let source = test_image();
        let err =
            encode_to_memory(format, &source, ImageOptions::new(90, true).unwrap()).unwrap_err();
        match err {
            ImageError::NoLosslessMode {
                format: name,
                reason,
            } => {
                assert_eq!(name, label);
                assert_eq!(reason, why);
            }
            other => panic!("{format:?}: expected NoLosslessMode, got {other}"),
        }
        encode_to_memory(format, &source, ImageOptions::default()).unwrap();
    }
}

#[test]
fn encoding_never_carries_metadata_across() {
    let source = smooth_image(16, 16);
    let plain = encode_to_memory(
        EncodeFormat::Jpeg,
        &source,
        ImageOptions::new(90, false).unwrap(),
    )
    .unwrap();
    let with_exif = crate::fixtures::jpeg_with_exif_orientation(&plain, 1);
    assert!(
        contains(&with_exif, b"Exif\x00\x00"),
        "the fixture must actually carry EXIF or this test proves nothing"
    );

    let decoded = decode_from_memory(&with_exif).unwrap();
    for format in EncodeFormat::ALL {
        for options in [
            ImageOptions::default(),
            ImageOptions::default().with_strip_metadata(true),
        ] {
            let out = encode_to_memory(format, &decoded, options).unwrap();
            assert!(
                !contains(&out, b"Exif"),
                "{format:?} (strip_metadata={}) wrote something EXIF-shaped",
                options.strip_metadata()
            );
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn encode_to_path_derives_the_format_from_the_extension() {
    let source = test_image();
    let (w, h, expected) = rgba(&source);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("photo.webp");
    encode_to_path(&path, &source, ImageOptions::default()).unwrap();
    let decoded = decode_from_path(&path).unwrap();
    assert_eq!(rgba(&decoded), (w, h, expected));
    assert_eq!(&std::fs::read(&path).unwrap()[..4], b"RIFF");
}

#[test]
fn encode_to_path_rejects_an_unknown_extension() {
    let source = test_image();
    let dir = tempfile::tempdir().unwrap();
    let err = encode_to_path(
        &dir.path().join("photo.avif"),
        &source,
        ImageOptions::default(),
    )
    .unwrap_err();
    match err {
        ImageError::UnsupportedInput { supported, .. } => {
            for ext in ENCODE_EXTENSIONS {
                assert!(supported.contains(ext), ".{ext} missing from {supported}");
            }
        }
        other => panic!("expected UnsupportedInput, got {other}"),
    }
}

#[test]
fn every_format_writes_a_decodeable_file() {
    for format in EncodeFormat::ALL {
        let side = if format == EncodeFormat::Icns { 16 } else { 8 };
        let source = smooth_image(side, side);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("photo.{}", format.extension()));
        encode_to_path(&path, &source, ImageOptions::default()).unwrap();
        let decoded = decode_from_path(&path).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (side, side),
            "{format:?}"
        );
    }
}
