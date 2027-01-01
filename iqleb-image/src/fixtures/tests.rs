use super::*;

#[test]
fn crc32_matches_the_png_specs_value() {
    assert_eq!(crc32(b"IEND"), 0xae42_6082);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn adler32_matches_the_zlib_reference_value() {
    assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    assert_eq!(adler32(b""), 1);
}

#[test]
fn the_crafted_png_is_structurally_a_png() {
    let png = png_declaring(20_000, 20_000);
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(&png[16..20], &20_000u32.to_be_bytes());
    assert_eq!(&png[20..24], &20_000u32.to_be_bytes());
    assert!(png.len() < 128, "{} bytes", png.len());
}
