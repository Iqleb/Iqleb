use iqleb_image::{decode_from_memory, decode_from_path, ImageError};

fn jpeg(frame: u8, after_scan: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, frame, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0];
    bytes.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0]);
    bytes.extend(after_scan);
    bytes
}

fn named(frame: u8) -> String {
    let name = match frame {
        0xC3 => "lossless",
        0xC5..=0xC7 => "differential",
        _ => "arithmetic-coded",
    };
    format!("{name} (SOF{})", frame - 0xC0)
}

const UNSUPPORTED: [u8; 10] = [0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF];

#[test]
fn every_unsupported_frame_marker_is_named_from_memory_and_from_a_file() {
    let dir = tempfile::tempdir().unwrap();
    for frame in UNSUPPORTED {
        let bytes = jpeg(frame, &[0x12, 0x34, 0xFF, 0xD9]);
        match decode_from_memory(&bytes) {
            Err(ImageError::UnsupportedJpegVariant { variant, .. }) => {
                assert_eq!(variant, named(frame));
            }
            other => panic!("{frame:#x}: {other:?}"),
        }
        let path = dir.path().join("variant.jpg");
        std::fs::write(&path, &bytes).unwrap();
        match decode_from_path(&path) {
            Err(error @ ImageError::UnsupportedJpegVariant { .. }) => {
                let text = error.to_string();
                assert!(text.contains(&named(frame)), "{text}");
                assert!(text.contains("re-save it as a baseline or progressive Huffman JPEG"));
            }
            other => panic!("{frame:#x}: {other:?}"),
        }
    }
}

#[test]
fn a_frame_marker_after_the_first_scan_is_not_read() {
    for frame in [0xC0, 0xC1, 0xC2] {
        let bytes = jpeg(frame, &[0xFF, 0xC9, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
        assert!(
            matches!(
                decode_from_memory(&bytes),
                Err(ImageError::InvalidImageData { .. })
            ),
            "{frame:#x}"
        );
    }
}

#[test]
fn a_corrupt_huffman_frame_keeps_the_invalid_wording() {
    for frame in [0xC0, 0xC1, 0xC2] {
        let bytes = jpeg(frame, &[0x12, 0x34, 0xFF, 0xD9]);
        let error = decode_from_memory(&bytes).unwrap_err();
        assert!(
            matches!(error, ImageError::InvalidImageData { .. }),
            "{frame:#x}: {error}"
        );
    }
}

#[test]
fn a_truncated_file_whose_frame_never_appears_keeps_the_invalid_wording() {
    let whole = jpeg(0xC9, &[]);
    for cut in [2, 4, 6, 10] {
        let error = decode_from_memory(&whole[..cut]).unwrap_err();
        assert!(
            matches!(error, ImageError::InvalidImageData { .. }),
            "{cut}: {error}"
        );
    }
    let garbage = [0xFF, 0xD8, 0x00, 0xC9, 0x01, 0x02];
    assert!(matches!(
        decode_from_memory(&garbage),
        Err(ImageError::InvalidImageData { .. })
    ));
}

#[test]
fn a_frame_marker_after_a_scan_with_no_earlier_frame_is_not_read() {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0];
    bytes.extend([0xFF, 0xC9, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
    assert!(matches!(
        decode_from_memory(&bytes),
        Err(ImageError::InvalidImageData { .. })
    ));
}

#[test]
fn the_first_frame_marker_decides_even_when_a_later_one_is_unsupported() {
    for frame in [0xC0, 0xC1, 0xC2] {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, frame, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0];
        bytes.extend([0xFF, 0xC9, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
        bytes.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0xFF, 0xD9]);
        assert!(
            matches!(
                decode_from_memory(&bytes),
                Err(ImageError::InvalidImageData { .. })
            ),
            "{frame:#x}"
        );
    }
}
