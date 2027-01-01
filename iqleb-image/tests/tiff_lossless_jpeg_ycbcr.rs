#[path = "support/decoded.rs"]
mod decoded;
#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

#[path = "support/lossless_jpeg_fixtures.rs"]
#[allow(dead_code)]
mod lossless;

use decoded::rgb;
use iqleb_image::{decode_from_memory, decode_from_path, ColorType, DecodedImage, ImageError};
use lossless::{encode, pattern, Spec};
use tiff_fixtures::Page;

fn with_segment(jpeg: &[u8], marker: u8, body: &[u8]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    out.extend([0xff, marker]);
    out.extend((body.len() as u16 + 2).to_be_bytes());
    out.extend(body);
    out.extend(&jpeg[2..]);
    out
}

fn jfif(length: usize) -> Vec<u8> {
    let mut body = b"JFIF\0".to_vec();
    body.resize(length, 1);
    body
}

fn adobe(transform: Option<u8>) -> Vec<u8> {
    let mut body = b"Adobe\0\x64\0\0\0\0".to_vec();
    body.extend(transform);
    body
}

fn colour() -> Vec<u16> {
    pattern(16 * 16 * 3, 8)
}

fn stream() -> Vec<u8> {
    encode(&Spec::new(8, 1), 16, 16, 3, &colour())
}

fn tagged(photometric: u16, jpeg: Vec<u8>) -> Vec<u8> {
    let page = Page::new(
        16,
        16,
        jpeg,
        &[
            (258, &[8, 8, 8]),
            (259, &[7]),
            (262, &[photometric]),
            (277, &[3]),
            (530, &[2, 2]),
        ],
    );
    tiff_fixtures::build(&[page]).0
}

fn decoded(bytes: &[u8]) -> Vec<Result<DecodedImage, ImageError>> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.tif");
    std::fs::write(&path, bytes).unwrap();
    vec![decode_from_path(&path), decode_from_memory(bytes)]
}

fn assert_rgb(bytes: &[u8]) {
    let want: Vec<u8> = colour().iter().map(|sample| *sample as u8).collect();
    for image in decoded(bytes) {
        let image = image.unwrap();
        assert_eq!(image.color_type(), ColorType::Rgb8);
        assert_eq!(rgb(&image), want);
    }
}

fn assert_refused_as_variant(bytes: &[u8]) {
    let [path, memory] = <[_; 2]>::try_from(decoded(bytes)).ok().unwrap();
    assert!(
        matches!(path, Err(ImageError::UnsupportedTiffPage { .. })),
        "{:?}",
        path.map(|image| image.color_type())
    );
    assert!(
        matches!(memory, Err(ImageError::UnsupportedTiffPage { .. })),
        "{:?}",
        memory.map(|image| image.color_type())
    );
}

#[test]
fn a_ycbcr_tag_over_an_untransformed_stream_reads_as_rgb() {
    assert_rgb(&tagged(6, stream()));
    assert_rgb(&tagged(6, with_segment(&stream(), 0xee, &adobe(Some(0)))));
}

#[test]
fn a_ycbcr_tag_over_a_transformed_stream_stays_refused() {
    assert_refused_as_variant(&tagged(6, with_segment(&stream(), 0xee, &adobe(Some(1)))));
    assert_refused_as_variant(&tagged(6, with_segment(&stream(), 0xe0, &jfif(14))));
}

#[test]
fn a_jfif_segment_counts_from_fourteen_bytes() {
    assert_rgb(&tagged(6, with_segment(&stream(), 0xe0, &jfif(13))));
    assert_refused_as_variant(&tagged(6, with_segment(&stream(), 0xe0, &jfif(14))));
}

#[test]
fn an_adobe_transform_counts_from_its_twelfth_byte() {
    assert_rgb(&tagged(6, with_segment(&stream(), 0xee, &adobe(None))));
    assert_refused_as_variant(&tagged(6, with_segment(&stream(), 0xee, &adobe(Some(2)))));
}

#[test]
fn an_rgb_tag_over_a_jfif_stream_keeps_its_samples() {
    assert_rgb(&tagged(2, with_segment(&stream(), 0xe0, &jfif(14))));
}

#[test]
fn a_stream_cut_after_a_marker_byte_is_refused() {
    for image in decoded(&tagged(6, vec![0xff, 0xd8, 0xff])) {
        assert!(image.is_err());
    }
}

#[test]
fn bytes_inside_a_segment_longer_than_the_head_never_count_as_markers() {
    let jpeg = stream();
    let scan = jpeg
        .windows(2)
        .position(|pair| pair == [0xff, 0xda])
        .unwrap();
    let mut body = vec![0, 16];
    body.extend(jfif(14));
    body.resize(0xffe0 - 2, 0);
    let mut long = jpeg[..scan].to_vec();
    long.extend([0xff, 0xe1, 0xff, 0xe0]);
    long.extend(body);
    long.extend(&jpeg[scan..]);
    assert_rgb(&tagged(6, long));
}

fn one_bit_codes(width: u16, height: u16, entropy: &[u8], tail: &[u8]) -> Vec<u8> {
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xc4, 0, 21, 0, 2];
    jpeg.extend([0; 15]);
    jpeg.extend([0, 8]);
    jpeg.extend([0xff, 0xc3, 0, 17, 8]);
    jpeg.extend(height.to_be_bytes());
    jpeg.extend(width.to_be_bytes());
    jpeg.extend([3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]);
    jpeg.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0, 3, 0, 1, 0, 0]);
    jpeg.extend(entropy);
    jpeg.extend([0xff, 0xd9]);
    jpeg.extend(tail);
    jpeg
}

fn four_by_four(jpeg: Vec<u8>) -> Vec<u8> {
    let page = Page::new(
        4,
        4,
        jpeg,
        &[
            (258, &[8, 8, 8]),
            (259, &[7]),
            (262, &[6]),
            (277, &[3]),
            (530, &[2, 2]),
        ],
    );
    tiff_fixtures::build(&[page]).0
}

#[test]
fn entropy_that_starts_with_a_stuffed_byte_is_not_read_as_markers() {
    let entropy = [0xff, 0, 1, 0, 0, 0, 0, 0, 0];
    let mut tail = vec![0xff; 400];
    tail.extend([0xff, 0xe0, 0, 16]);
    tail.extend(jfif(14));
    let bytes = four_by_four(one_bit_codes(4, 4, &entropy, &tail));
    for image in decoded(&bytes) {
        assert_eq!(image.unwrap().color_type(), ColorType::Rgb8);
    }
}

#[test]
fn an_end_marker_before_the_frame_leaves_the_page_to_the_baseline_decoder() {
    let whole = one_bit_codes(4, 4, &[0xff, 0, 1, 0, 0, 0, 0, 0, 0], &[]);
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xd9, 0, 2];
    jpeg.extend(&whole[2..]);
    let path = decoded(&four_by_four(jpeg)).remove(0);
    assert!(
        matches!(
            path,
            Err(ImageError::InvalidImage {
                source: image::ImageError::Decoding(_),
                ..
            })
        ),
        "{:?}",
        path.map(|image| image.color_type())
    );
}
