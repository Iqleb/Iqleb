use iqleb_image::{
    decode_for_inspection, decode_from_memory, decode_from_path, jpeg_stream,
    read_header_from_memory, ImageError, PdfColor,
};

const FINER_CHROMA: &[u8] = include_bytes!("support/finer_chroma.jpg");
const VERTICAL_THREE: &[u8] = include_bytes!("support/vertical_three.jpg");

fn jpeg(frame: u8, precision: u8, sampling: &[u8]) -> Vec<u8> {
    let length = 8 + 3 * sampling.len() as u8;
    let mut bytes = vec![0xFF, 0xD8, 0xFF, frame, 0, length, precision, 0, 1, 0, 1];
    bytes.push(sampling.len() as u8);
    for (index, factors) in sampling.iter().enumerate() {
        bytes.extend([index as u8 + 1, *factors, 0]);
    }
    bytes.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0x34, 0xFF, 0xD9]);
    bytes
}

fn variant(bytes: &[u8]) -> Option<String> {
    match decode_from_memory(bytes) {
        Err(ImageError::UnsupportedJpegVariant { variant, .. }) => Some(variant),
        _ => None,
    }
}

fn invalid(bytes: &[u8]) -> bool {
    matches!(
        decode_from_memory(bytes),
        Err(ImageError::InvalidImageData { .. })
    )
}

const FINER: &str = "chroma sampled finer than luma across the image";

#[test]
fn chroma_sampled_finer_than_luma_across_the_image_is_refused() {
    for sampling in [
        &[0x11, 0x21, 0x21][..],
        &[0x11, 0x41, 0x41],
        &[0x12, 0x22, 0x22],
        &[0x11, 0x11, 0x22],
        &[0x11, 0x22, 0x11],
        &[0x21, 0x11, 0x41],
        &[0x11, 0x11, 0x11, 0x22],
    ] {
        for frame in [0xC0, 0xC1, 0xC2] {
            let found = variant(&jpeg(frame, 8, sampling));
            assert_eq!(
                found,
                Some(format!("{FINER} (SOF{})", frame - 0xC0)),
                "{frame:#x} {sampling:x?}"
            );
        }
    }
}

#[test]
fn layouts_that_decode_correctly_are_not_refused() {
    for sampling in [
        &[0x11][..],
        &[0x11, 0x11, 0x11],
        &[0x22, 0x11, 0x11],
        &[0x21, 0x11, 0x11],
        &[0x12, 0x11, 0x11],
        &[0x41, 0x21, 0x11],
        &[0x11, 0x12, 0x12],
        &[0x21, 0x22, 0x22],
        &[0x22, 0x12, 0x21],
        &[0x22, 0x11, 0x11, 0x22],
    ] {
        for frame in [0xC0, 0xC1, 0xC2] {
            let bytes = jpeg(frame, 8, sampling);
            assert!(invalid(&bytes), "{frame:#x} {sampling:x?}");
        }
    }
}

#[test]
fn horizontal_sampling_factor_three_is_refused_on_any_component() {
    for sampling in [
        &[0x31, 0x11, 0x11][..],
        &[0x32, 0x11, 0x11],
        &[0x11, 0x31, 0x31],
        &[0x22, 0x31, 0x11],
        &[0x31],
    ] {
        for frame in [0xC0, 0xC1, 0xC2] {
            let found = variant(&jpeg(frame, 8, sampling));
            assert_eq!(
                found,
                Some(format!("sampling factor 3 (SOF{})", frame - 0xC0)),
                "{frame:#x} {sampling:x?}"
            );
        }
    }
}

#[test]
fn vertical_sampling_factor_three_is_not_refused() {
    for sampling in [
        &[0x13, 0x11, 0x11][..],
        &[0x23, 0x11, 0x11],
        &[0x11, 0x13, 0x13],
        &[0x13, 0x13, 0x13],
        &[0x13, 0x11, 0x13],
        &[0x21, 0x11, 0x13],
        &[0x13],
    ] {
        for frame in [0xC0, 0xC1, 0xC2] {
            assert!(
                invalid(&jpeg(frame, 8, sampling)),
                "{frame:#x} {sampling:x?}"
            );
        }
    }
}

#[test]
fn finer_chroma_is_refused_when_pixels_are_decoded_but_not_when_only_the_header_is_read() {
    for sampling in [&[0x11, 0x21, 0x21][..], &[0x11, 0x11, 0x22]] {
        let bytes = jpeg(0xC0, 8, sampling);
        assert!(variant(&bytes).is_some());
        let header = read_header_from_memory(&bytes);
        assert!(
            !matches!(header, Err(ImageError::UnsupportedJpegVariant { .. })),
            "{sampling:x?}: {header:?}"
        );
    }
}

#[test]
fn horizontal_factor_three_and_twelve_bit_are_refused_when_only_the_header_is_read() {
    for bytes in [jpeg(0xC0, 8, &[0x31, 0x11, 0x11]), jpeg(0xC1, 12, &[0x11])] {
        assert!(matches!(
            read_header_from_memory(&bytes),
            Err(ImageError::UnsupportedJpegVariant { .. })
        ));
    }
}

#[test]
fn twelve_bit_precision_is_refused_as_a_variant_for_extended_and_progressive_frames() {
    for frame in [0xC1, 0xC2] {
        let found = variant(&jpeg(frame, 12, &[0x11]));
        assert_eq!(
            found,
            Some(format!("12-bit precision (SOF{})", frame - 0xC0))
        );
    }
}

#[test]
fn other_precisions_and_damaged_frames_keep_the_invalid_wording() {
    for precision in [0, 4, 16] {
        for frame in [0xC0, 0xC1, 0xC2] {
            assert!(invalid(&jpeg(frame, precision, &[0x11])), "{precision}");
        }
    }
    assert!(invalid(&jpeg(0xC0, 12, &[0x11])));
    assert!(invalid(&jpeg(0xC0, 8, &[0x00, 0x51, 0x51])));
    assert!(invalid(&jpeg(0xC0, 8, &[0x11, 0x51, 0x51])));
    assert!(invalid(&jpeg(0xC0, 8, &[0x01, 0x11, 0x11])));
    assert!(invalid(&jpeg(0xC0, 8, &[0x11, 0x10, 0x10])));
    assert!(invalid(&jpeg(0xC0, 8, &[])));
    let mut cut = jpeg(0xC0, 8, &[0x11, 0x21, 0x21]);
    cut.truncate(14);
    assert!(invalid(&cut));
    let mut short = jpeg(0xC0, 8, &[0x11, 0x21, 0x21]);
    short[5] = 8;
    assert!(invalid(&short));
    let mut one_byte_short = jpeg(0xC0, 8, &[0x11, 0x21, 0x21]);
    one_byte_short[5] -= 1;
    one_byte_short.remove(4 + usize::from(one_byte_short[5]));
    assert!(invalid(&one_byte_short));
}

#[test]
fn the_refusal_reads_the_same_from_a_file_with_the_variant_wording() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sampling.jpg");
    for (bytes, name) in [
        (jpeg(0xC0, 8, &[0x11, 0x21, 0x21]), FINER),
        (jpeg(0xC0, 8, &[0x31, 0x11, 0x11]), "sampling factor 3"),
        (jpeg(0xC1, 12, &[0x11]), "12-bit precision"),
    ] {
        std::fs::write(&path, bytes).unwrap();
        let error = decode_from_path(&path).unwrap_err();
        assert!(matches!(error, ImageError::UnsupportedJpegVariant { .. }));
        let text = error.to_string();
        assert!(text.contains(name), "{text}");
        assert!(text.contains("re-save it as a baseline or progressive Huffman JPEG"));
        assert!(!text.contains("isn't valid"), "{text}");
    }
}

fn fixture_path(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn a_real_finer_chroma_file_is_refused_for_pixels_but_inspected_and_embedded() {
    let (_dir, path) = fixture_path("finer.jpg", FINER_CHROMA);
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::UnsupportedJpegVariant { .. })
    ));
    assert!(matches!(
        decode_from_memory(FINER_CHROMA),
        Err(ImageError::UnsupportedJpegVariant { .. })
    ));
    let inspected = decode_for_inspection(&path, None).unwrap();
    assert_eq!((inspected.width(), inspected.height()), (16, 8));
    let sheet = decode_for_inspection(&path, Some(0)).unwrap();
    assert_eq!((sheet.width(), sheet.height()), (16, 8));
    let stream = jpeg_stream(&path).unwrap().unwrap();
    assert_eq!((stream.width, stream.height), (16, 8));
    assert_eq!(stream.color, PdfColor::Rgb);
}

#[test]
fn inspection_keeps_every_other_refusal_and_frame_bound() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("three.jpg", jpeg(0xC0, 8, &[0x31, 0x11, 0x11])),
        ("twelve.jpg", jpeg(0xC1, 12, &[0x11])),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(
            decode_for_inspection(&path, None),
            Err(ImageError::UnsupportedJpegVariant { .. })
        ));
    }
    let (_dir, path) = fixture_path("finer.jpg", FINER_CHROMA);
    assert!(decode_for_inspection(&path, Some(1)).is_err());
}

#[test]
fn a_real_vertical_factor_three_file_decodes() {
    let image = decode_from_memory(VERTICAL_THREE).unwrap();
    assert_eq!((image.width(), image.height()), (16, 8));
    let (_dir, path) = fixture_path("vertical.jpg", VERTICAL_THREE);
    assert!(decode_from_path(&path).is_ok());
    assert!(jpeg_stream(&path).unwrap().is_some());
}
