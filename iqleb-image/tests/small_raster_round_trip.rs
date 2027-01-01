use image::{DynamicImage, ImageBuffer};
use iqleb_image::{
    decode_from_memory, decode_from_path, encode_to_memory, encode_to_path, DecodedImage,
    EncodeFormat, ImageOptions,
};

fn ramp8(channels: usize) -> Vec<u8> {
    (0..13 * 9 * channels)
        .map(|i| (i * 7 % 256) as u8)
        .collect()
}

fn ramp16(channels: usize) -> Vec<u16> {
    (0..13 * 9 * channels)
        .map(|i| (i * 2_579 % 65_536) as u16)
        .collect()
}

fn images8() -> Vec<DynamicImage> {
    vec![
        DynamicImage::ImageLuma8(ImageBuffer::from_raw(13, 9, ramp8(1)).unwrap()),
        DynamicImage::ImageLumaA8(ImageBuffer::from_raw(13, 9, ramp8(2)).unwrap()),
        DynamicImage::ImageRgb8(ImageBuffer::from_raw(13, 9, ramp8(3)).unwrap()),
        DynamicImage::ImageRgba8(ImageBuffer::from_raw(13, 9, ramp8(4)).unwrap()),
    ]
}

fn images16() -> Vec<DynamicImage> {
    vec![
        DynamicImage::ImageLuma16(ImageBuffer::from_raw(13, 9, ramp16(1)).unwrap()),
        DynamicImage::ImageLumaA16(ImageBuffer::from_raw(13, 9, ramp16(2)).unwrap()),
        DynamicImage::ImageRgb16(ImageBuffer::from_raw(13, 9, ramp16(3)).unwrap()),
        DynamicImage::ImageRgba16(ImageBuffer::from_raw(13, 9, ramp16(4)).unwrap()),
    ]
}

fn encoded(format: EncodeFormat, source: &DynamicImage, lossless: bool) -> Vec<u8> {
    encode_to_memory(
        format,
        &DecodedImage::from_dynamic(source.clone()),
        ImageOptions::default().with_lossless(lossless),
    )
    .unwrap()
}

fn held_at(format: EncodeFormat, bytes: &[u8]) -> DecodedImage {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("held.{}", format.extension()));
    std::fs::write(&path, bytes).unwrap();
    let from_path = decode_from_path(&path).unwrap();
    let from_memory = decode_from_memory(bytes).unwrap();
    assert_eq!(from_memory.to_rgba8(), from_path.to_rgba8());
    from_path
}

fn round_trip(format: EncodeFormat, source: &DynamicImage) -> Vec<u8> {
    held_at(format, &encoded(format, source, true)).to_rgba8().2
}

#[test]
fn eight_bit_layouts_round_trip_exactly_through_tga_and_pnm() {
    for format in [EncodeFormat::Tga, EncodeFormat::Pnm] {
        for source in images8() {
            if format == EncodeFormat::Tga && source.color() == image::ColorType::La8 {
                continue;
            }
            let back = round_trip(format, &source);
            assert_eq!(
                back,
                source.to_rgba8().into_raw(),
                "{format:?} {:?}",
                source.color()
            );
        }
    }
}

#[test]
fn tga_writes_grey_with_alpha_as_rgba_so_other_readers_agree() {
    let source = images8().remove(1);
    let back = held_at(
        EncodeFormat::Tga,
        &encoded(EncodeFormat::Tga, &source, false),
    );
    assert_eq!(back.color_type(), iqleb_image::ColorType::Rgba8);
    assert_eq!(back.to_rgba8().2, source.to_rgba8().into_raw());
    assert!(encode_to_memory(
        EncodeFormat::Tga,
        &DecodedImage::from_dynamic(source),
        ImageOptions::default().with_lossless(true)
    )
    .is_err());
}

#[test]
fn rgb_and_rgba_round_trip_exactly_through_qoi() {
    for source in images8().into_iter().skip(2) {
        let back = round_trip(EncodeFormat::Qoi, &source);
        assert_eq!(back, source.to_rgba8().into_raw(), "{:?}", source.color());
    }
}

#[test]
fn sixteen_bit_layouts_keep_their_depth_in_pnm() {
    for source in images16() {
        let bytes = encoded(EncodeFormat::Pnm, &source, true);
        let back = held_at(EncodeFormat::Pnm, &bytes);
        let original = DecodedImage::from_dynamic(source.clone());
        assert_eq!(back.color_type(), original.color_type());
        assert_eq!(
            encode_to_memory(
                EncodeFormat::Png,
                &back,
                ImageOptions::default().with_lossless(true)
            )
            .unwrap(),
            encoded(EncodeFormat::Png, &source, true)
        );
    }
}

#[test]
fn pnm_headers_name_the_variant_by_layout() {
    let heads = [
        (0usize, &b"P5\n13 9\n255\n"[..]),
        (2, b"P6\n13 9\n255\n"),
        (
            1,
            b"P7\nWIDTH 13\nHEIGHT 9\nDEPTH 2\nMAXVAL 255\nTUPLTYPE GRAYSCALE_ALPHA\nENDHDR\n",
        ),
        (
            3,
            b"P7\nWIDTH 13\nHEIGHT 9\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        ),
    ];
    let sources = images8();
    for (at, head) in heads {
        let bytes = encoded(EncodeFormat::Pnm, &sources[at], false);
        assert!(bytes.starts_with(head), "{at}");
    }
    let deep = encoded(EncodeFormat::Pnm, &images16()[2], false);
    assert!(deep.starts_with(b"P6\n13 9\n65535\n"));
}

#[test]
fn qoi_records_the_srgb_colour_space_and_channel_count() {
    let sources = images8();
    for (at, channels) in [(2usize, 3u8), (3, 4)] {
        let bytes = encoded(EncodeFormat::Qoi, &sources[at], false);
        assert_eq!(&bytes[..4], b"qoif");
        assert_eq!(&bytes[4..12], &[0, 0, 0, 13, 0, 0, 0, 9]);
        assert_eq!(&bytes[12..14], &[channels, 0]);
        assert_eq!(&bytes[bytes.len() - 8..], &[0, 0, 0, 0, 0, 0, 0, 1]);
    }
}

#[test]
fn qoi_and_tga_reduce_wider_layouts_to_eight_bits_without_losing_alpha() {
    let sixteen = images16();
    for format in [EncodeFormat::Qoi, EncodeFormat::Tga] {
        let bytes = encoded(format, &sixteen[3], false);
        let back = held_at(format, &bytes);
        assert_eq!(back.color_type(), iqleb_image::ColorType::Rgba8);
        assert_eq!(back.to_rgba8().2, sixteen[3].to_rgba8().into_raw());
    }
}

#[test]
fn lossless_is_refused_where_the_format_cannot_hold_the_samples() {
    let sixteen = images16();
    for format in [EncodeFormat::Tga, EncodeFormat::Qoi] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("out.{}", format.extension()));
        let refused = encode_to_path(
            &path,
            &DecodedImage::from_dynamic(sixteen[2].clone()),
            ImageOptions::default().with_lossless(true),
        );
        assert!(refused.is_err());
        assert!(!path.exists());
    }
    let grey = DecodedImage::from_dynamic(images8()[0].clone());
    assert!(encode_to_memory(
        EncodeFormat::Qoi,
        &grey,
        ImageOptions::default().with_lossless(true)
    )
    .is_err());
}

#[test]
fn long_runs_and_repeated_colours_round_trip_through_qoi() {
    let mut pixels = Vec::new();
    for i in 0..300u32 {
        let value = match i / 100 {
            0 => [10, 20, 30, 255],
            1 => [250, 0, 0, 128],
            _ => [(i % 4) as u8 * 60, 5, 6, 255],
        };
        pixels.extend_from_slice(&value);
    }
    let source = DynamicImage::ImageRgba8(ImageBuffer::from_raw(300, 1, pixels.clone()).unwrap());
    let bytes = encoded(EncodeFormat::Qoi, &source, false);
    assert!(bytes.len() < pixels.len());
    let back = decode_from_memory(&bytes).unwrap();
    assert_eq!(back.to_rgba8().2, pixels);
}
