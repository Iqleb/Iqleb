use super::support::*;
use super::*;

const JPEG_YCBCR_SIZE: u32 = 16;

fn jpeg_ycbcr_pixels() -> Vec<u8> {
    (0..JPEG_YCBCR_SIZE * JPEG_YCBCR_SIZE)
        .flat_map(|index| {
            if index % JPEG_YCBCR_SIZE < JPEG_YCBCR_SIZE / 2 {
                [200, 30, 30]
            } else {
                [30, 30, 200]
            }
        })
        .collect()
}

fn jpeg_ycbcr_page() -> fixture::Page {
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100)
        .encode(
            &jpeg_ycbcr_pixels(),
            JPEG_YCBCR_SIZE,
            JPEG_YCBCR_SIZE,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    fixture::Page::new(
        JPEG_YCBCR_SIZE,
        JPEG_YCBCR_SIZE,
        jpeg,
        &[(258, &[8, 8, 8]), (259, &[7]), (262, &[6]), (277, &[3])],
    )
}

fn assert_ycbcr_pixels(decoded: Result<crate::DecodedImage, ImageError>) {
    let expected = jpeg_ycbcr_pixels();
    let (width, height, rgba) = decoded.unwrap().to_rgba8();
    assert_eq!((width, height), (JPEG_YCBCR_SIZE, JPEG_YCBCR_SIZE));
    for (pixel, expected) in rgba.chunks(4).zip(expected.chunks(3)) {
        assert_eq!(pixel[3], 255);
        for (got, want) in pixel.iter().zip(expected) {
            assert!(got.abs_diff(*want) <= 8, "{pixel:?} vs {expected:?}");
        }
    }
}

#[test]
fn jpeg_compressed_ycbcr_pages_decode_to_rgb() {
    let bytes = fixture::build(&[jpeg_ycbcr_page()]).0;
    let (_dir, path) = write_fixture(&bytes, "ycbcr.tiff");
    assert_eq!(page_count(&path).unwrap(), 1);
    for decoded in [
        decode_page(&path, 0),
        crate::decode_from_path(&path),
        crate::decode_from_memory(&bytes),
    ] {
        assert_ycbcr_pixels(decoded);
    }
}

#[test]
#[ignore = "zune-jpeg 0.5.15 upsamples the last visible chroma column against the MCU padding instead of replicating the edge"]
fn jpeg_ycbcr_pages_with_subsampled_chroma_decode_the_last_column_like_libjpeg() {
    let page = fixture::Page::new(
        24,
        16,
        crate::fixtures::edge_jpeg(true),
        &[
            (258, &[8, 8, 8]),
            (259, &[7]),
            (262, &[6]),
            (277, &[3]),
            (530, &[2, 2]),
        ],
    );
    let (_dir, path) = write_fixture(&fixture::build(&[page]).0, "subsampled.tiff");
    let (width, height, rgba) = decode_page(&path, 0).unwrap().to_rgba8();
    for row in 0..height as usize {
        let start = ((row + 1) * width as usize - 1) * 4;
        let got = &rgba[start..start + 3];
        assert!(
            got.iter()
                .zip(crate::fixtures::EDGE_LAST_COLUMN)
                .all(|(got, want)| got.abs_diff(want) <= 3),
            "row {row}: {got:?} vs {:?}",
            crate::fixtures::EDGE_LAST_COLUMN
        );
    }
}

const FULL_RANGE_REFERENCE: [u32; 12] = [0, 1, 255, 1, 128, 1, 255, 1, 128, 1, 255, 1];

const REC601_COEFFICIENTS: [u32; 6] = [299, 1000, 587, 1000, 114, 1000];

#[test]
fn jpeg_ycbcr_pages_with_rational_reference_tags_decode() {
    let page = jpeg_ycbcr_page()
        .rational(529, &REC601_COEFFICIENTS)
        .rational(532, &FULL_RANGE_REFERENCE);
    let (_dir, path) = write_fixture(&fixture::build(&[page]).0, "rational.tiff");
    for decoded in [decode_page(&path, 0), crate::decode_from_path(&path)] {
        assert_ycbcr_pixels(decoded);
    }
}

#[test]
fn jpeg_ycbcr_pages_with_unusable_rational_reference_are_refused() {
    for (tag, values) in [
        (532, vec![128, 1, 128, 1, 128, 1, 255, 1, 128, 1, 255, 1]),
        (532, vec![0, 0, 255, 1, 128, 1, 255, 1, 128, 1, 255, 1]),
        (529, vec![299, 0, 587, 1000, 114, 1000]),
        (529, vec![299, 1000, 0, 1000, 114, 1000]),
    ] {
        let page = jpeg_ycbcr_page().rational(tag, &values);
        let (_dir, path) = write_fixture(&fixture::build(&[page]).0, "unusable.tiff");
        assert!(decode_page(&path, 0).is_err(), "{tag} {values:?}");
    }
}

#[test]
fn ycbcr_conversion_honours_coefficients_and_reference_levels() {
    let studio = [16., 235., 128., 240., 128., 240.];
    let convert = |coefficients, reference, samples: [u8; 3]| {
        let image = ycbcr_image(1, 1, coefficients, reference, &samples).unwrap();
        image.to_rgb8().into_raw()
    };
    let full = [0., 255., 128., 255., 128., 255.];
    assert_eq!(
        convert([0.299, 0.587, 0.114], full, [128, 128, 128]),
        [128; 3]
    );
    assert_eq!(
        convert([0.299, 0.587, 0.114], studio, [16, 128, 128]),
        [0; 3]
    );
    assert_eq!(
        convert([0.299, 0.587, 0.114], studio, [235, 128, 128]),
        [255; 3]
    );
    assert_eq!(
        convert([0.2126, 0.7152, 0.0722], full, [100, 128, 255]),
        [255, 41, 100]
    );
}
