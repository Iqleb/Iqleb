use super::support::*;
use super::*;

fn alpha_page(bits: u16, sample_format: u16, extra: u16, pixels: Vec<u8>) -> Vec<u8> {
    fixture::build(&[fixture::Page::new(
        3,
        1,
        pixels,
        &[
            (258, &[bits; 4]),
            (262, &[2]),
            (277, &[4]),
            (338, &[extra]),
            (339, &[sample_format; 4]),
        ],
    )])
    .0
}

fn decoded_alpha_page(bytes: &[u8]) -> DecodedImage {
    let (_dir, path) = write_fixture(bytes, "alpha.tiff");
    crate::decode_from_path(&path).unwrap()
}

fn le16(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

#[test]
fn associated_alpha_rgba8_is_unpremultiplied() {
    let pixels = vec![100, 50, 25, 128, 0, 0, 0, 0, 200, 0, 0, 128];
    let associated = decoded_alpha_page(&alpha_page(8, 1, 1, pixels.clone()));
    assert_eq!(
        associated.to_rgba8().2,
        vec![199, 99, 49, 128, 0, 0, 0, 0, 255, 0, 0, 128]
    );
    let unassociated = decoded_alpha_page(&alpha_page(8, 1, 2, pixels.clone()));
    assert_eq!(unassociated.to_rgba8().2, pixels);
}

#[test]
fn associated_alpha_rgba16_is_unpremultiplied() {
    let pixels = [16384, 8192, 4096, 32768, 0, 0, 0, 0, 65535, 0, 0, 32768];
    let associated = decoded_alpha_page(&alpha_page(16, 1, 1, le16(&pixels)));
    assert_eq!(
        associated.inner().to_rgba16().into_raw(),
        vec![32767, 16383, 8191, 32768, 0, 0, 0, 0, 65535, 0, 0, 32768]
    );
    let unassociated = decoded_alpha_page(&alpha_page(16, 1, 2, le16(&pixels)));
    assert_eq!(unassociated.inner().to_rgba16().into_raw(), pixels);
}

fn grey_alpha_page(bits: u16, extra: u16, pixels: Vec<u8>) -> Vec<u8> {
    fixture::build(&[fixture::Page::new(
        3,
        1,
        pixels,
        &[(258, &[bits; 2]), (262, &[1]), (277, &[2]), (338, &[extra])],
    )])
    .0
}

fn planar_rgba_page(bits: u16, extra: u16, chunky: &[u8]) -> Vec<u8> {
    planar_page(bits, 1, &[extra], chunky)
}

fn planar_page(bits: u16, format: u16, extras: &[u16], chunky: &[u8]) -> Vec<u8> {
    let width = 3u32;
    let samples = 3 + extras.len();
    let sample_count = samples as u32;
    let bytes = usize::from(bits / 8);
    let plane_bytes = width as usize * bytes;
    let planes: Vec<Vec<u8>> = (0..samples)
        .map(|plane| {
            chunky
                .chunks_exact(samples * bytes)
                .flat_map(|pixel| pixel[plane * bytes..(plane + 1) * bytes].to_vec())
                .collect()
        })
        .collect();
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    for plane in &planes {
        out.extend_from_slice(plane);
    }
    let arrays_at = out.len() as u32;
    for plane in 0..sample_count {
        out.extend_from_slice(&(8 + plane * plane_bytes as u32).to_le_bytes());
    }
    for _ in 0..samples {
        out.extend_from_slice(&(plane_bytes as u32).to_le_bytes());
    }
    let bits_at = out.len() as u32;
    for _ in 0..samples {
        out.extend_from_slice(&bits.to_le_bytes());
    }
    let formats_at = out.len() as u32;
    for _ in 0..samples {
        out.extend_from_slice(&format.to_le_bytes());
    }
    let extras = extras
        .iter()
        .rev()
        .fold(0, |value, extra| value << 16 | u32::from(*extra));
    let entries: [(u16, u16, u32, u32); 12] = [
        (256, 4, 1, width),
        (257, 4, 1, 1),
        (258, 3, sample_count, bits_at),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, sample_count, arrays_at),
        (277, 3, 1, sample_count),
        (278, 4, 1, 1),
        (279, 4, sample_count, arrays_at + 4 * sample_count),
        (284, 3, 1, 2),
        (338, 3, sample_count - 3, extras),
        (339, 3, sample_count, formats_at),
    ];
    fixture::with_directory(out, entries.to_vec())
}

#[test]
fn associated_alpha_grey_alpha8_is_unpremultiplied() {
    let pixels = vec![100, 128, 0, 0, 200, 128];
    let associated = decoded_alpha_page(&grey_alpha_page(8, 1, pixels.clone()));
    assert_eq!(
        associated.to_rgba8().2,
        vec![199, 199, 199, 128, 0, 0, 0, 0, 255, 255, 255, 128]
    );
    let unassociated = decoded_alpha_page(&grey_alpha_page(8, 2, pixels.clone()));
    assert_eq!(
        unassociated.to_rgba8().2,
        vec![100, 100, 100, 128, 0, 0, 0, 0, 200, 200, 200, 128]
    );
}

#[test]
fn associated_alpha_grey_alpha16_is_unpremultiplied() {
    let pixels = [7773, 32903, 0, 0, 65535, 32903];
    let associated = decoded_alpha_page(&grey_alpha_page(16, 1, le16(&pixels)));
    assert_eq!(
        associated.inner().to_rgba16().into_raw(),
        vec![15481, 15481, 15481, 32903, 0, 0, 0, 0, 65535, 65535, 65535, 32903]
    );
    let unassociated = decoded_alpha_page(&grey_alpha_page(16, 2, le16(&pixels)));
    assert_eq!(
        unassociated.inner().to_rgba16().into_raw(),
        vec![7773, 7773, 7773, 32903, 0, 0, 0, 0, 65535, 65535, 65535, 32903]
    );
}

#[test]
fn associated_alpha_planar_rgba8_matches_chunky() {
    let pixels = vec![100, 50, 25, 128, 0, 0, 0, 0, 200, 0, 0, 128];
    let chunky = decoded_alpha_page(&alpha_page(8, 1, 1, pixels.clone()));
    let planar = decoded_alpha_page(&planar_rgba_page(8, 1, &pixels));
    assert_eq!(planar.to_rgba8(), chunky.to_rgba8());
    let unassociated = decoded_alpha_page(&planar_rgba_page(8, 2, &pixels));
    assert_eq!(unassociated.to_rgba8().2, pixels);
}

#[test]
fn associated_alpha_planar_rgba16_matches_chunky() {
    let samples = [16384, 8192, 4096, 32768, 0, 0, 0, 0, 65535, 0, 0, 32768];
    let pixels = le16(&samples);
    let chunky = decoded_alpha_page(&alpha_page(16, 1, 1, pixels.clone()));
    let planar = decoded_alpha_page(&planar_rgba_page(16, 1, &pixels));
    assert_eq!(
        planar.inner().to_rgba16().into_raw(),
        chunky.inner().to_rgba16().into_raw()
    );
    let unassociated = decoded_alpha_page(&planar_rgba_page(16, 2, &pixels));
    assert_eq!(unassociated.inner().to_rgba16().into_raw(), samples);
}

#[test]
fn associated_alpha_rgba32f_is_unpremultiplied() {
    let pixels = [
        0.25f32, 0.125, 0.0625, 0.5, 0., 0., 0., 0., 0.5, 0.5, 0.5, 1.,
    ];
    let bytes: Vec<u8> = pixels
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    let associated = decoded_alpha_page(&alpha_page(32, 3, 1, bytes.clone()));
    assert_eq!(
        associated.inner().to_rgba32f().into_raw(),
        vec![0.5, 0.25, 0.125, 0.5, 0., 0., 0., 0., 0.5, 0.5, 0.5, 1.]
    );
    let unassociated = decoded_alpha_page(&alpha_page(32, 3, 2, bytes));
    assert_eq!(unassociated.inner().to_rgba32f().into_raw(), pixels);
}

fn with_spare(pixels: &[u8], bytes: usize) -> Vec<u8> {
    pixels
        .chunks_exact(4 * bytes)
        .flat_map(|pixel| [pixel, &pixel[..bytes]].concat())
        .collect()
}

fn spare_alpha_page(bits: u16, extras: [u16; 2], pixels: &[u8]) -> Vec<u8> {
    fixture::build(&[fixture::Page::new(
        3,
        1,
        with_spare(pixels, usize::from(bits / 8)),
        &[(258, &[bits; 5]), (262, &[2]), (277, &[5]), (338, &extras)],
    )])
    .0
}

#[test]
fn associated_alpha_before_a_spare_sample_is_unpremultiplied() {
    let wide = le16(&[16384, 8192, 4096, 32768, 0, 0, 0, 0, 65535, 0, 0, 32768]);
    for (bits, pixels) in [
        (8, vec![100, 50, 25, 128, 0, 0, 0, 0, 200, 0, 0, 128]),
        (16, wide),
    ] {
        for extra in [1, 2] {
            let plain = decoded_alpha_page(&alpha_page(bits, 1, extra, pixels.clone()));
            let spare = decoded_alpha_page(&spare_alpha_page(bits, [extra, 0], &pixels));
            assert_eq!(spare.inner(), plain.inner(), "{bits} {extra}");
        }
    }
}

#[test]
fn associated_alpha_in_planes_that_cannot_be_converted_is_refused_by_name() {
    for (bits, format, extras) in [
        (8, 1, &[1, 0][..]),
        (16, 1, &[1, 0]),
        (32, 3, &[1]),
        (32, 3, &[1, 0]),
    ] {
        let samples = 3 + extras.len();
        let pixels = vec![0; 3 * samples * usize::from(bits / 8u16)];
        assert_refused_everywhere(
            &planar_page(bits, format, extras, &pixels),
            "associated alpha in separate planes with these samples is unsupported",
        );
    }
}

#[test]
fn straight_alpha_in_planes_keeps_its_samples() {
    let floats = [0.25f32, 0.125, 0.5, 0.5, 1., 0., 0.5, 0., 0.5, 0.5, 0.5, 1.];
    let pixels: Vec<u8> = floats
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    for (bytes, spare) in [(pixels.clone(), false), (with_spare(&pixels, 4), true)] {
        let extras: &[u16] = if spare { &[2, 0] } else { &[2] };
        let image = decoded_alpha_page(&planar_page(32, 3, extras, &bytes));
        assert_eq!(image.inner().to_rgba32f().into_raw(), floats, "{spare}");
    }
}
