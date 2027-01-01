#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;
#[path = "../src/fixtures.rs"]
#[allow(dead_code)]
mod fixtures;

use animation_fixtures::crc32;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use iqleb_image::{
    damaged_text, decode_failure_text, decode_frame, decode_frames, decode_from_memory,
    decode_from_path, read_header_from_memory, read_header_from_path, ImageError,
};
use std::io::Cursor;

const BAD_ADLER: [u8; 67] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x37, 0x6e, 0xf9,
    0x24, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0x60, 0x00, 0x00, 0xab,
    0xad, 0xad, 0x32, 0x0e, 0x16, 0x9b, 0xd8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

fn with_bad_adler32(bytes: &[u8], kind: &[u8; 4]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let at = out.windows(4).position(|name| name == kind).unwrap() - 4;
    let end = at + 8 + u32::from_be_bytes(out[at..at + 4].try_into().unwrap()) as usize;
    out[end - 1] ^= 0xff;
    let crc = crc32(&out[at + 4..end]);
    out[end..end + 4].copy_from_slice(&crc.to_be_bytes());
    out
}

fn encode_png(image: DynamicImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn assert_refused_as_damaged(error: ImageError, label: &str) {
    let source = match error {
        ImageError::InvalidImage { source, .. } | ImageError::InvalidImageData { source, .. } => {
            source
        }
        other => panic!("{label}: unexpected {other:?}"),
    };
    let failure = decode_failure_text(&source);
    let damaged = damaged_text("PNG", &source);
    assert_eq!(damaged, "the PNG data is damaged", "{label}");
    for text in [&failure, &damaged] {
        assert!(!text.contains("WrongChecksum"), "{label}: {text}");
        assert!(!text.contains("Corrupt deflate"), "{label}: {text}");
        assert!(!text.contains("Format error decoding"), "{label}: {text}");
    }
}

#[test]
fn a_wrong_zlib_checksum_in_the_idat_stream_is_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad_adler.png");
    std::fs::write(&path, BAD_ADLER).unwrap();
    assert!(read_header_from_memory(&BAD_ADLER).is_ok());
    assert!(read_header_from_path(&path).is_ok());
    assert_refused_as_damaged(decode_from_memory(&BAD_ADLER).unwrap_err(), "memory");
    assert_refused_as_damaged(decode_from_path(&path).unwrap_err(), "path");
}

#[test]
fn wrong_adler32_in_interlaced_16_bit_and_palette_pngs_is_refused_as_damaged() {
    let rgb8 = encode_png(DynamicImage::ImageRgba8(RgbaImage::from_fn(
        16,
        16,
        |x, y| Rgba([(x * 13) as u8, (y * 17) as u8, 99, 255]),
    )));
    let rgba16 = encode_png(DynamicImage::ImageRgba16(image::ImageBuffer::from_fn(
        8,
        8,
        |x, y| {
            Rgba([
                (x * 4000) as u16,
                (y * 4000) as u16,
                ((x + y) * 2000) as u16,
                65_535,
            ])
        },
    )));
    let cases = [
        ("rgb8", with_bad_adler32(&rgb8, b"IDAT")),
        (
            "interlaced",
            with_bad_adler32(&fixtures::interlaced_gray_png(17, 13), b"IDAT"),
        ),
        ("16-bit", with_bad_adler32(&rgba16, b"IDAT")),
        (
            "palette",
            with_bad_adler32(
                &fixtures::indexed_png(
                    4,
                    &[[10, 20, 30, 255], [200, 100, 50, 255]],
                    &[0, 1, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 0, 1, 1],
                ),
                b"IDAT",
            ),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (label, bytes) in cases {
        assert!(
            image::load_from_memory_with_format(&bytes, ImageFormat::Png).is_ok(),
            "{label} should only differ by Adler-32"
        );
        let path = dir.path().join(format!("{label}.png"));
        std::fs::write(&path, &bytes).unwrap();
        assert_refused_as_damaged(decode_from_memory(&bytes).unwrap_err(), label);
        assert_refused_as_damaged(decode_from_path(&path).unwrap_err(), label);
    }
}

#[test]
fn wrong_adler32_in_apng_idat_or_fdat_is_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let narrow = animation_fixtures::apng();
    let wide = animation_fixtures::apng_wide(
        4,
        4,
        6,
        &[
            ([0, 0, 4, 4], 0, 0, [1000, 2000, 3000, 65_535]),
            ([0, 0, 4, 4], 0, 0, [4000, 5000, 6000, 65_535]),
        ],
    );
    let cases = [
        ("apng-8-idat", with_bad_adler32(&narrow, b"IDAT"), 0usize),
        ("apng-8-fdat", with_bad_adler32(&narrow, b"fdAT"), 1usize),
        ("apng-16-idat", with_bad_adler32(&wide, b"IDAT"), 0usize),
        ("apng-16-fdat", with_bad_adler32(&wide, b"fdAT"), 1usize),
    ];
    for (label, bytes, bad_frame) in cases {
        let path = dir.path().join(format!("{label}.png"));
        std::fs::write(&path, &bytes).unwrap();
        assert_refused_as_damaged(decode_frame(&path, bad_frame).unwrap_err(), label);
        let mut streamed_error = None;
        let result = decode_frames(&path, |frame| {
            if let Err(err) = frame {
                streamed_error = Some(err);
                return false;
            }
            true
        });
        let err = result.err().or(streamed_error).unwrap();
        assert_refused_as_damaged(err, label);
    }
}
