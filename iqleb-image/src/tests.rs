use super::*;

fn bmp(reserved: [u8; 4], offset: u32) -> Vec<u8> {
    let mut head = b"BM\x36\0\0\0".to_vec();
    head.extend_from_slice(&reserved);
    head.extend_from_slice(&offset.to_le_bytes());
    head
}

#[test]
fn signatures_name_every_supported_format_and_nothing_near_them() {
    let accepted: Vec<(Vec<u8>, DecodeFormat)> = vec![
        (b"\x89PNG\r\n\x1a\n".to_vec(), DecodeFormat::Png),
        (b"\xff\xd8\xff\xe0".to_vec(), DecodeFormat::Jpeg),
        (b"GIF87a".to_vec(), DecodeFormat::Gif),
        (b"GIF89a".to_vec(), DecodeFormat::Gif),
        (b"II*\0".to_vec(), DecodeFormat::Tiff),
        (b"MM\0*".to_vec(), DecodeFormat::Tiff),
        (b"II+\0".to_vec(), DecodeFormat::Tiff),
        (b"MM\0+".to_vec(), DecodeFormat::Tiff),
        (b"RIFF\x10\0\0\0WEBPVP8 ".to_vec(), DecodeFormat::Webp),
        (bmp([0; 4], 26), DecodeFormat::Bmp),
        (bmp([0; 4], 54), DecodeFormat::Bmp),
    ];
    for (head, format) in accepted {
        assert_eq!(
            DecodeFormat::from_signature(&head),
            Some(format),
            "{head:?}"
        );
    }
    let rejected: Vec<Vec<u8>> = vec![
        bmp([1, 0, 0, 0], 54),
        bmp([0, 0, 0, 1], 54),
        bmp([0; 4], 25),
        b"BM is the start of a text".to_vec(),
        b"RIFF\x10\0\0\0WAVEfmt ".to_vec(),
        b"\x89PN".to_vec(),
        b"GIF8".to_vec(),
        b"GIF88a".to_vec(),
        b"II*".to_vec(),
        b"II*\x01".to_vec(),
        b"MM\0".to_vec(),
        b"\xff\xd8".to_vec(),
        Vec::new(),
    ];
    for head in rejected {
        assert_eq!(DecodeFormat::from_signature(&head), None, "{head:?}");
    }
}

#[test]
fn every_registered_extension_maps_to_a_decode_format() {
    for ext in DECODE_EXTENSIONS {
        assert!(
            DecodeFormat::from_extension(ext).is_some(),
            ".{ext} is registered but from_extension doesn't recognize it"
        );
    }
}

#[test]
fn from_extension_is_case_insensitive_and_rejects_unknown_extensions() {
    for (ext, expected) in [
        ("png", DecodeFormat::Png),
        ("PNG", DecodeFormat::Png),
        ("jpg", DecodeFormat::Jpeg),
        ("JPEG", DecodeFormat::Jpeg),
        ("jfif", DecodeFormat::Jpeg),
        ("JFIF", DecodeFormat::Jpeg),
        ("bmp", DecodeFormat::Bmp),
        ("tif", DecodeFormat::Tiff),
        ("TIFF", DecodeFormat::Tiff),
        ("webp", DecodeFormat::Webp),
        ("gif", DecodeFormat::Gif),
    ] {
        assert_eq!(DecodeFormat::from_extension(ext), Some(expected), "{ext}");
    }
    for ext in ["yaml", "avif", "png2", "", "docx", "jpgx"] {
        assert_eq!(DecodeFormat::from_extension(ext), None, ".{ext}");
    }
}

#[test]
fn from_path_matches_from_extension_and_reports_the_path() {
    assert!(matches!(
        DecodeFormat::from_path(Path::new("photo.JPEG")),
        Ok(DecodeFormat::Jpeg)
    ));
    assert!(matches!(
        DecodeFormat::from_path(Path::new("photo.jfif")),
        Ok(DecodeFormat::Jpeg)
    ));
    assert!(matches!(
        DecodeFormat::from_path(Path::new("photo.JFIF")),
        Ok(DecodeFormat::Jpeg)
    ));
    let err = DecodeFormat::from_path(Path::new("notes.docx")).unwrap_err();
    assert_eq!(err.to_string(), "'notes.docx' isn't an image Iqleb reads — expected .png, .jpg, .jpeg, .jfif, .bmp, .tif, .tiff, .webp, .gif, .tga, .pbm, .pgm, .ppm, .pnm, .pam, .qoi, .ico and .icns.");
    assert!(DecodeFormat::from_path(Path::new("README")).is_err());
}

#[test]
fn encode_from_extension_accepts_the_same_aliases_as_decode() {
    for ext in ENCODE_EXTENSIONS {
        assert!(
            EncodeFormat::from_extension(ext).is_some(),
            ".{ext} is registered as an encode extension but from_extension doesn't recognize it"
        );
    }
    assert_eq!(
        EncodeFormat::from_extension("jpeg"),
        Some(EncodeFormat::Jpeg)
    );
    assert_eq!(
        EncodeFormat::from_extension("tif"),
        Some(EncodeFormat::Tiff)
    );
    assert_eq!(EncodeFormat::from_extension("avif"), None);
}

#[test]
fn every_format_maps_to_the_matching_image_format_and_back() {
    for format in DecodeFormat::ALL {
        assert_eq!(
            DecodeFormat::from_extension(format.extension()),
            Some(format),
            "{format:?}"
        );
        assert_eq!(
            format.image_format(),
            image::ImageFormat::from_extension(format.extension()),
            "{format:?}"
        );
    }
    for format in EncodeFormat::ALL {
        assert_eq!(
            EncodeFormat::from_extension(format.extension()),
            Some(format),
            "{format:?}"
        );
    }
}

#[test]
fn encode_capabilities_are_pinned_per_format() {
    let table: [(EncodeFormat, bool); 6] = [
        (EncodeFormat::Png, true),
        (EncodeFormat::Jpeg, false),
        (EncodeFormat::Bmp, true),
        (EncodeFormat::Tiff, true),
        (EncodeFormat::Webp, true),
        (EncodeFormat::Gif, false),
    ];
    for (format, lossless) in table {
        assert_eq!(format.supports_lossless(), lossless, "{format:?}");
    }
}

#[test]
fn the_decode_and_encode_sets_are_modeled_separately() {
    for (decode, encode) in DecodeFormat::ALL.iter().zip(EncodeFormat::ALL.iter()) {
        assert_eq!(decode.extension(), encode.extension());
    }
}

#[test]
fn quality_is_validated_at_construction() {
    assert!(matches!(
        ImageOptions::new(0, false),
        Err(ImageError::InvalidQuality { given: 0 })
    ));
    assert!(matches!(
        ImageOptions::new(101, false),
        Err(ImageError::InvalidQuality { given: 101 })
    ));
    for quality in MIN_QUALITY..=MAX_QUALITY {
        assert!(ImageOptions::new(quality, false).is_ok(), "q={quality}");
    }
    assert!(ImageOptions::default().with_quality(0).is_err());
    assert_eq!(
        ImageOptions::default().with_quality(50).unwrap().quality(),
        50
    );
}

#[test]
fn options_are_defaulted_sane_and_chainable() {
    let defaults = ImageOptions::default();
    assert_eq!(defaults.quality(), DEFAULT_QUALITY);
    assert!(!defaults.lossless());
    assert!(!defaults.strip_metadata());
    assert_eq!(defaults.png_preset(), None);
    assert!(defaults.with_lossless(true).lossless());
    assert_eq!(
        defaults.with_png_preset(Some(PngPreset::Fast)).png_preset(),
        Some(PngPreset::Fast)
    );
    assert_eq!(
        ImageOptions::new(90, false).unwrap(),
        ImageOptions::default()
    );
}

#[test]
fn each_builder_preserves_the_other_fields() {
    let all_set = ImageOptions::default()
        .with_quality(42)
        .unwrap()
        .with_lossless(true)
        .with_strip_metadata(true)
        .with_png_preset(Some(PngPreset::Best));
    assert_eq!(all_set.quality(), 42);
    assert!(all_set.lossless());
    assert!(all_set.strip_metadata());
    assert_eq!(all_set.png_preset(), Some(PngPreset::Best));

    let requalified = all_set.with_quality(7).unwrap();
    assert_eq!(requalified.quality(), 7);
    assert!(requalified.lossless());
    assert!(requalified.strip_metadata());
    assert_eq!(requalified.png_preset(), Some(PngPreset::Best));

    let unstripped = all_set.with_strip_metadata(false);
    assert_eq!(unstripped.quality(), 42);
    assert!(unstripped.lossless());
    assert!(!unstripped.strip_metadata());
    assert_eq!(unstripped.png_preset(), Some(PngPreset::Best));

    let represet = all_set.with_png_preset(Some(PngPreset::Fast));
    assert_eq!(represet.quality(), 42);
    assert!(represet.lossless());
    assert!(represet.strip_metadata());
    assert_eq!(represet.png_preset(), Some(PngPreset::Fast));

    assert!(matches!(
        all_set.with_quality(0),
        Err(ImageError::InvalidQuality { given: 0 })
    ));
}

#[test]
fn png_presets_parse_and_display() {
    for (raw, expected) in [
        ("default", PngPreset::Default),
        ("DEFAULT", PngPreset::Default),
        ("fast", PngPreset::Fast),
        ("Fast", PngPreset::Fast),
        ("best", PngPreset::Best),
        ("BEST", PngPreset::Best),
    ] {
        assert_eq!(raw.parse::<PngPreset>().unwrap(), expected);
        assert_eq!(expected.to_string(), expected.as_str());
    }
    for bad in ["", "none", "ultra", "faster", "100"] {
        let err = bad.parse::<PngPreset>().unwrap_err();
        assert!(matches!(err, ImageError::InvalidPngPreset { .. }));
        assert!(err.to_string().contains("PNG preset must be one of"));
    }
}

#[test]
fn color_types_label_themselves() {
    for (color, label) in [
        (ColorType::L8, "L8"),
        (ColorType::La8, "LA8"),
        (ColorType::Rgb8, "RGB8"),
        (ColorType::Rgba8, "RGBA8"),
        (ColorType::L16, "L16"),
        (ColorType::La16, "LA16"),
        (ColorType::Rgb16, "RGB16"),
        (ColorType::Rgba16, "RGBA16"),
        (ColorType::Rgb32F, "RGB32F"),
        (ColorType::Rgba32F, "RGBA32F"),
        (ColorType::Other, "other"),
    ] {
        assert_eq!(color.label(), label);
    }
}

#[test]
fn the_extension_sentence_matches_the_list() {
    assert_eq!(extension_sentence(&["png"]), ".png");
    assert_eq!(
        extension_sentence(&["png", "jpg", "gif"]),
        ".png, .jpg and .gif"
    );
}
