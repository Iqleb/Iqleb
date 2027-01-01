use image::{DynamicImage, ImageBuffer, Rgba};
use iqleb_image::{decode_from_memory, encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

const BASE: [u8; 4] = [100, 100, 100, 255];

fn body(pixels: &[[u8; 4]]) -> Vec<u8> {
    let raw: Vec<u8> = pixels.iter().flatten().copied().collect();
    let image = DynamicImage::ImageRgba8(
        ImageBuffer::<Rgba<u8>, _>::from_raw(pixels.len() as u32, 1, raw).unwrap(),
    );
    let bytes = encode_to_memory(
        EncodeFormat::Qoi,
        &DecodedImage::from_dynamic(image),
        ImageOptions::default(),
    )
    .unwrap();
    bytes[14..bytes.len() - 8].to_vec()
}

fn second(delta: [i32; 3]) -> Vec<u8> {
    let next = [
        (100 + delta[0]) as u8,
        (100 + delta[1]) as u8,
        (100 + delta[2]) as u8,
        255,
    ];
    body(&[BASE, next])[4..].to_vec()
}

fn rgb(delta: [i32; 3]) -> Vec<u8> {
    vec![
        0xfe,
        (100 + delta[0]) as u8,
        (100 + delta[1]) as u8,
        (100 + delta[2]) as u8,
    ]
}

#[test]
fn the_first_pixel_after_black_opaque_is_written_in_full() {
    assert_eq!(body(&[BASE])[..4], [0xfe, 100, 100, 100]);
}

#[test]
fn small_differences_use_the_diff_chunk_between_minus_two_and_one() {
    assert_eq!(second([1, 1, 1]), [0x7f]);
    assert_eq!(second([-2, -2, -2]), [0x40]);
    assert_eq!(second([0, 1, -2]), [0x40 | (2 << 4 | 3 << 2)]);
}

#[test]
fn a_difference_of_two_leaves_the_diff_chunk_for_the_luma_chunk() {
    assert_eq!(second([2, 0, 0]), [0xa0, 0xa8]);
    assert_eq!(second([0, 2, 0]), [0xa2, 0x66]);
}

#[test]
fn luma_covers_green_differences_from_minus_32_to_31() {
    assert_eq!(second([31, 31, 31]), [0xbf, 0x88]);
    assert_eq!(second([-32, -32, -32]), [0x80, 0x88]);
    assert_eq!(second([32, 32, 32]), rgb([32, 32, 32]));
    assert_eq!(second([-33, -33, -33]), rgb([-33, -33, -33]));
}

#[test]
fn luma_covers_red_and_blue_offsets_from_green_from_minus_8_to_7() {
    assert_eq!(second([7, 0, 0]), [0xa0, 0xf8]);
    assert_eq!(second([-8, 0, 0]), [0xa0, 0x08]);
    assert_eq!(second([8, 0, 0]), rgb([8, 0, 0]));
    assert_eq!(second([-9, 0, 0]), rgb([-9, 0, 0]));
    assert_eq!(second([0, 0, 7]), [0xa0, 0x8f]);
    assert_eq!(second([0, 0, -8]), [0xa0, 0x80]);
    assert_eq!(second([0, 0, 8]), rgb([0, 0, 8]));
    assert_eq!(second([0, 0, -9]), rgb([0, 0, -9]));
}

#[test]
fn a_changed_alpha_is_written_as_rgba_and_a_repeated_colour_as_an_index() {
    let translucent = [100, 100, 100, 128];
    assert_eq!(body(&[BASE, translucent])[4..], [0xff, 100, 100, 100, 128]);
    assert_eq!(body(&[BASE, translucent, BASE])[9..], [17]);
}

#[test]
fn runs_are_split_at_sixty_two_pixels_and_a_tail_run_is_flushed() {
    for (repeats, expected) in [
        (1usize, vec![0xc0]),
        (10, vec![0xc9]),
        (61, vec![0xfc]),
        (62, vec![0xfd]),
        (63, vec![0xfd, 0xc0]),
        (124, vec![0xfd, 0xfd]),
        (125, vec![0xfd, 0xfd, 0xc0]),
    ] {
        let pixels = vec![BASE; repeats + 1];
        assert_eq!(body(&pixels)[4..], expected[..], "{repeats} repeats");
    }
}

#[test]
fn every_chunk_kind_decodes_to_the_pixels_the_specification_gives() {
    let mut bytes = b"qoif".to_vec();
    bytes.extend_from_slice(&7u32.to_be_bytes());
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&[4, 0]);
    bytes.extend_from_slice(&[0xff, 10, 20, 30, 40]);
    bytes.push(0x40 | (3 << 4 | 1 << 2 | 2));
    bytes.extend_from_slice(&[0xa5, 0xa5]);
    bytes.push(0xc0 | 1);
    bytes.push(12);
    bytes.extend_from_slice(&[0xfe, 1, 2, 3]);
    bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    let decoded = decode_from_memory(&bytes).unwrap().to_rgba8().2;
    let expected: Vec<u8> = [
        [10, 20, 30, 40],
        [11, 19, 30, 40],
        [18, 24, 32, 40],
        [18, 24, 32, 40],
        [18, 24, 32, 40],
        [10, 20, 30, 40],
        [1, 2, 3, 40],
    ]
    .into_iter()
    .flatten()
    .collect();
    assert_eq!(decoded, expected);
}

#[test]
fn a_colour_difference_wraps_around_a_byte_as_the_specification_says() {
    let mut bytes = b"qoif".to_vec();
    bytes.extend_from_slice(&2u32.to_be_bytes());
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(&[3, 0]);
    bytes.extend_from_slice(&[0xfe, 255, 0, 128]);
    bytes.push(0x40 | (3 << 4 | 3));
    let decoded = decode_from_memory(&bytes).unwrap().to_rgba8().2;
    assert_eq!(decoded, [255, 0, 128, 255, 0, 254, 129, 255]);
}
