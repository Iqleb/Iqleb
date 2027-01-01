use super::*;

pub(super) fn encoded(image: image::DynamicImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

pub(super) fn variants() -> Vec<(&'static str, Vec<u8>)> {
    let rgba = image::RgbaImage::from_fn(7, 5, |x, y| {
        image::Rgba([(x * 30) as u8, (y * 40) as u8, (x + y) as u8, 200 + x as u8])
    });
    let rgb16 = image::ImageBuffer::from_fn(7, 5, |x, y| {
        image::Rgb([(x * 9000) as u16, (y * 12000) as u16, 777 + x as u16])
    });
    let rgba8 = crate::encode_to_memory(
        EncodeFormat::Png,
        &crate::DecodedImage::from_rgba8(7, 5, rgba.into_raw()).unwrap(),
        ImageOptions::default(),
    )
    .unwrap();
    vec![
        ("rgba8", rgba8),
        ("rgb16", encoded(image::DynamicImage::ImageRgb16(rgb16))),
        (
            "palette",
            indexed_png(
                7,
                &[[1, 2, 3, 255], [9, 8, 7, 100]],
                &(0..35).map(|i| (i * i / 3 % 2) as u8).collect::<Vec<_>>(),
            ),
        ),
        ("adam7", interlaced_gray_png(7, 5)),
        ("apng", fixture::apng_declaring(8, 4)),
    ]
}

pub(super) fn pixels(png: &[u8]) -> (u32, u32, Vec<u8>) {
    decode_from_memory(png).unwrap().to_rgba8()
}

pub(super) fn hostile_trailers() -> Vec<(&'static str, Vec<u8>)> {
    let good = exif_chunk(6);
    let mut bad_crc = good.clone();
    let last = bad_crc.len() - 1;
    bad_crc[last] ^= 0xff;
    let mut oversize_tiff = exif_chunk(6)[8..8 + 26].to_vec();
    oversize_tiff.resize(MAX_EXIF_BYTES as usize + 1, 0);
    let mut truncated = good[..good.len() - 7].to_vec();
    truncated[3] = 40;
    vec![
        ("bad crc", bad_crc),
        ("oversize", png_chunk(b"eXIf", &oversize_tiff)),
        (
            "not tiff",
            png_chunk(b"eXIf", b"not an exif payload at all"),
        ),
        ("empty", png_chunk(b"eXIf", &[])),
        ("lying length", truncated),
        (
            "huge length",
            [&u32::MAX.to_be_bytes()[..], b"eXIf"].concat(),
        ),
    ]
}

pub(super) fn trailing(png: &[u8]) -> Option<image::metadata::Orientation> {
    trailing_exif(&mut Cursor::new(png)).unwrap().orientation
}

pub(super) fn unchanged(png: &[u8], chunk: &[u8], label: &str) {
    for after in [false, true] {
        let hostile = with_chunk(png, chunk, after);
        assert_eq!(pixels(&hostile), pixels(png), "{label} after={after}");
        assert!(
            !read_header_from_memory(&hostile).unwrap().reoriented,
            "{label} after={after}"
        );
    }
}
