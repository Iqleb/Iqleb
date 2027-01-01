use iqleb_image::decode_from_memory;

pub const RAW_SAMPLES: &[u8] = include_bytes!("raw_samples.jpg");
pub const RAW_SAMPLES_FOUR: &[u8] = include_bytes!("raw_samples_four.jpg");
pub const JFIF: [u8; 18] = [
    0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0,
];
const TOLERANCE: u8 = 1;

pub fn adobe(transform: u8) -> Vec<u8> {
    let mut segment = vec![0xFF, 0xEE, 0, 14, b'A', b'd', b'o', b'b', b'e'];
    segment.extend([0, 100, 0, 0, 0, 0, transform]);
    segment
}

pub fn pixels(bytes: &[u8]) -> Vec<u8> {
    decode_from_memory(bytes).unwrap().to_rgba8().2
}

fn worst_difference(left: &[u8], right: &[u8]) -> u8 {
    left.iter()
        .zip(right)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap()
}

pub fn assert_same(found: &[u8], expected: &[u8], what: &str) {
    let worst = worst_difference(found, expected);
    assert!(worst <= TOLERANCE, "{what} differs by {worst}");
}

pub fn assert_different(left: &[u8], right: &[u8]) {
    assert!(worst_difference(left, right) > 100);
}
