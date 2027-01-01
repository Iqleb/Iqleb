use std::path::PathBuf;

use iqleb_image::{damaged_text, frame_count, ImageError};

fn gif(flags: u8, blocks: &[u8]) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(&[2, 0, 2, 0, flags, 0, 0]);
    if flags & 0x80 != 0 {
        bytes.extend(std::iter::repeat_n(7, 3 << ((flags & 7) + 1)));
    }
    bytes.extend_from_slice(blocks);
    bytes
}

fn write(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("probe.gif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn holds_no_image_text(bytes: &[u8]) -> Option<bool> {
    let (_dir, path) = write(bytes);
    match frame_count(&path) {
        Err(ImageError::InvalidImage { source, .. }) => {
            Some(damaged_text("GIF", &source) == "the file holds no image")
        }
        _ => None,
    }
}

#[test]
fn a_trailer_before_any_image_block_holds_no_image_whatever_the_colour_table() {
    for flags in [0x00, 0x80, 0x81, 0x82, 0x87] {
        for blocks in [
            &b";"[..],
            b"\x21\xfe\x02hi\x00;",
            b"\x21\xf9\x04\x00\x00\x00\x00\x00;",
            b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00;",
            b"\x21\xfe\x01;\x00;",
            b"\x21\xfe\x01a\x01b\x00;",
            b"\x21\xfe\x00;",
            b"\x21\xfe\x01a\x00\x21\xf9\x04\x00\x00\x00\x00\x00;",
            b"\x00;",
            b"\x00\x00\x21\xfe\x01a\x00\x00;",
        ] {
            assert_eq!(
                holds_no_image_text(&gif(flags, blocks)),
                Some(true),
                "{flags:#x} {blocks:?}"
            );
        }
    }
}

#[test]
fn a_gif_cut_before_its_trailer_is_not_a_gif_without_an_image() {
    for flags in [0x00, 0x80, 0x82] {
        for blocks in [
            &b""[..],
            b"\x21",
            b"\x21\xfe",
            b"\x21\xfe\x02hi",
            b"\x21\xfe\x02hi\x00",
            b"\x21\xfe\x01;\x00",
            b"\x21\xfe\x03;;",
            b"\x2c\x3b\x00",
            b"\x2c",
            b"\x00",
        ] {
            assert_eq!(
                holds_no_image_text(&gif(flags, blocks)),
                Some(false),
                "{flags:#x} {blocks:?}"
            );
        }
    }
    for length in [0, 3, 6, 10, 12, 13] {
        let bytes = gif(0x80, b"");
        assert_eq!(
            holds_no_image_text(&bytes[..length]),
            Some(false),
            "{length}"
        );
    }
}

#[test]
fn a_gif_with_an_image_block_is_not_a_gif_without_an_image() {
    let mut bytes = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut bytes, 2, 2, &[0, 0, 0, 255, 255, 255]).unwrap();
        let frame = gif::Frame::from_indexed_pixels(2, 2, vec![0, 1, 1, 0], None);
        encoder.write_frame(&frame).unwrap();
    }
    let (_dir, path) = write(&bytes);
    assert_eq!(frame_count(&path).unwrap(), 1);
}

#[test]
fn a_library_error_that_says_the_same_words_is_not_a_gif_without_an_image() {
    use image::error::{DecodingError, ImageFormatHint};
    use image::{ImageError as Error, ImageFormat};

    let error = Error::Decoding(DecodingError::new(
        ImageFormatHint::Exact(ImageFormat::Gif),
        "the file holds no image",
    ));
    assert_eq!(damaged_text("GIF", &error), "the GIF data is damaged");
}
