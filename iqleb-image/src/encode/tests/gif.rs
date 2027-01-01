use super::*;

#[test]
fn gif_round_trips_a_small_palette_exactly() {
    let source = test_image();
    let decoded = encode_decode(EncodeFormat::Gif, &source, ImageOptions::default());
    let (w, h, got) = rgba(&decoded);
    let (_, _, expected) = rgba(&source);
    assert_eq!((w, h), (4, 4));
    for (got_px, expected_px) in got.chunks(4).zip(expected.chunks(4)) {
        assert_eq!(&got_px[..3], &expected_px[..3]);
        assert_eq!(got_px[3], 255);
    }
}

fn gif_has_no_global_colour_table(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF89a") && bytes[10] & 0x80 == 0
}

fn grey_ramp(levels: u32) -> DecodedImage {
    let pixels = (0..levels * 4)
        .flat_map(|i| {
            let v = (i % levels) as u8;
            [v, v, v, 255]
        })
        .collect();
    DecodedImage::from_rgba8(levels, 4, pixels).unwrap()
}

#[test]
fn gif_writes_no_placeholder_global_colour_table() {
    let transparent = DecodedImage::from_rgba8(2, 1, vec![9, 9, 9, 0, 200, 10, 10, 255]).unwrap();
    for source in [grey_ramp(256), grey_ramp(2), test_image(), transparent] {
        let bytes = encode_to_memory(EncodeFormat::Gif, &source, ImageOptions::default()).unwrap();
        assert!(gif_has_no_global_colour_table(&bytes));
    }
}

#[test]
fn gif_keeps_a_256_level_ramp_exact_without_a_global_table() {
    let source = grey_ramp(256);
    let bytes = encode_to_memory(EncodeFormat::Gif, &source, ImageOptions::default()).unwrap();
    assert!(gif_has_no_global_colour_table(&bytes));
    let decoded = decode_from_memory(&bytes).unwrap();
    assert_eq!(rgba(&decoded), rgba(&source));
}

fn noisy_with_transparent(side: u32, transparent: &[usize]) -> DecodedImage {
    let mut state = 7u32;
    let mut next = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    };
    let mut pixels: Vec<u8> = (0..side * side)
        .flat_map(|_| [next(), next(), next(), 255])
        .collect();
    for &index in transparent {
        pixels[index * 4 + 3] = 0;
    }
    DecodedImage::from_rgba8(side, side, pixels).unwrap()
}

fn transparent_set(image: &DecodedImage) -> Vec<usize> {
    let (_, _, pixels) = rgba(image);
    pixels
        .chunks(4)
        .enumerate()
        .filter(|(_, px)| px[3] == 0)
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn gif_keeps_opaque_pixels_opaque_when_few_pixels_are_transparent() {
    for transparent in [vec![0], vec![0, 1], vec![0, 5, 77, 900], (0..16).collect()] {
        let source = noisy_with_transparent(64, &transparent);
        let decoded = encode_decode(EncodeFormat::Gif, &source, ImageOptions::default());
        assert_eq!(transparent_set(&decoded), transparent);
    }
}

#[test]
fn gif_keeps_opaque_pixels_opaque_just_past_256_colours() {
    let pixels: Vec<u8> = (0..1024usize)
        .flat_map(|i| {
            let v = (i % 257) as u8;
            let alpha = if i == 0 { 0 } else { 255 };
            [v, (i % 257 / 256) as u8, 0, alpha]
        })
        .collect();
    let source = DecodedImage::from_rgba8(32, 32, pixels).unwrap();
    let decoded = encode_decode(EncodeFormat::Gif, &source, ImageOptions::default());
    assert_eq!(transparent_set(&decoded), vec![0]);
}

fn colours_with_transparent_corner(colours: usize) -> DecodedImage {
    let pixels: Vec<u8> = (0..colours + 1)
        .flat_map(|i| {
            let alpha = if i == 0 { 0 } else { 255 };
            [(i % 256) as u8, (i / 256) as u8, 3, alpha]
        })
        .collect();
    DecodedImage::from_rgba8(colours as u32 + 1, 1, pixels).unwrap()
}

#[test]
fn gif_keeps_255_opaque_colours_exact_beside_a_transparent_pixel() {
    let source = colours_with_transparent_corner(255);
    let decoded = encode_decode(EncodeFormat::Gif, &source, ImageOptions::default());
    let (_, _, got) = rgba(&decoded);
    let (_, _, expected) = rgba(&source);
    assert_eq!(transparent_set(&decoded), vec![0]);
    for (got_px, expected_px) in got.chunks(4).zip(expected.chunks(4)).skip(1) {
        assert_eq!(got_px, expected_px);
    }
}

#[test]
fn gif_keeps_opaque_pixels_opaque_at_exactly_256_opaque_colours() {
    let source = colours_with_transparent_corner(256);
    let decoded = encode_decode(EncodeFormat::Gif, &source, ImageOptions::default());
    assert_eq!(transparent_set(&decoded), vec![0]);
}

#[test]
fn gif_output_with_quantized_transparency_is_deterministic() {
    let source = noisy_with_transparent(64, &[0, 9]);
    let first = encode_to_memory(EncodeFormat::Gif, &source, ImageOptions::default()).unwrap();
    for _ in 0..8 {
        let again = encode_to_memory(EncodeFormat::Gif, &source, ImageOptions::default()).unwrap();
        assert_eq!(first, again);
    }
}
