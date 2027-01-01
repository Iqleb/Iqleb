use std::io::Cursor;
use std::path::Path;

use iqleb_image::{
    decode_from_memory, decode_from_path, read_header_from_memory, ColorType, ImageError,
};
use tiff::encoder::{colortype, TiffEncoder, TiffKind};

fn write<K: TiffKind>(mut encoder: TiffEncoder<&mut Cursor<Vec<u8>>, K>, grey: bool) {
    if grey {
        let pixels: Vec<u8> = (0..16 * 16).map(|i| i as u8).collect();
        encoder
            .write_image::<colortype::Gray8>(16, 16, &pixels)
            .unwrap();
    } else {
        let pixels: Vec<u8> = (0..4 * 3 * 3).map(|i| (i * 7) as u8).collect();
        encoder
            .write_image::<colortype::RGB8>(4, 3, &pixels)
            .unwrap();
    }
}

fn little_endian(big: bool, grey: bool) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    if big {
        write(TiffEncoder::new_big(&mut bytes).unwrap(), grey);
    } else {
        write(TiffEncoder::new(&mut bytes).unwrap(), grey);
    }
    bytes.into_inner()
}

fn big_endian_grey() -> Vec<u8> {
    let entries: [(u16, u16, u64); 9] = [
        (256, 3, 2),
        (257, 3, 1),
        (258, 3, 8),
        (259, 3, 1),
        (262, 3, 1),
        (273, 16, 0),
        (277, 3, 1),
        (278, 3, 1),
        (279, 16, 2),
    ];
    let data_at = 16 + 8 + entries.len() as u64 * 20 + 8;
    let mut bytes = b"MM\0\x2b\0\x08\0\0".to_vec();
    bytes.extend_from_slice(&16u64.to_be_bytes());
    bytes.extend_from_slice(&(entries.len() as u64).to_be_bytes());
    for (tag, kind, value) in entries {
        let value = if tag == 273 { data_at } else { value };
        bytes.extend_from_slice(&tag.to_be_bytes());
        bytes.extend_from_slice(&kind.to_be_bytes());
        bytes.extend_from_slice(&1u64.to_be_bytes());
        let mut field = [0u8; 8];
        if kind == 3 {
            field[..2].copy_from_slice(&(value as u16).to_be_bytes());
        } else {
            field = value.to_be_bytes();
        }
        bytes.extend_from_slice(&field);
    }
    bytes.extend_from_slice(&0u64.to_be_bytes());
    bytes.extend_from_slice(&[0x11, 0xee]);
    bytes
}

fn from_both(bytes: &[u8]) -> (ColorType, (u32, u32, Vec<u8>)) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.tif");
    std::fs::write(&path, bytes).unwrap();
    let on_disk = decode_from_path(&path).unwrap();
    let in_memory = decode_from_memory(bytes).unwrap();
    let header = read_header_from_memory(bytes).unwrap();
    assert_eq!(
        (header.width, header.height),
        (on_disk.width(), on_disk.height())
    );
    assert_eq!(in_memory.color_type(), on_disk.color_type());
    assert_eq!(in_memory.to_rgba8(), on_disk.to_rgba8());
    (in_memory.color_type(), in_memory.to_rgba8())
}

#[test]
fn a_little_endian_grey_bigtiff_from_memory_matches_the_path_route() {
    let (colour, (width, height, pixels)) = from_both(&little_endian(true, true));
    assert_eq!((colour, width, height), (ColorType::L8, 16, 16));
    assert_eq!(&pixels[4 * 17..4 * 18], &[17, 17, 17, 255]);
}

#[test]
fn a_little_endian_rgb_bigtiff_from_memory_matches_the_path_route() {
    let (colour, (width, height, pixels)) = from_both(&little_endian(true, false));
    assert_eq!((colour, width, height), (ColorType::Rgb8, 4, 3));
    assert_eq!(&pixels[4..8], &[21, 28, 35, 255]);
}

#[test]
fn a_big_endian_grey_bigtiff_from_memory_matches_the_path_route() {
    let (colour, (width, height, pixels)) = from_both(&big_endian_grey());
    assert_eq!((colour, width, height), (ColorType::L8, 2, 1));
    assert_eq!(pixels, vec![0x11, 0x11, 0x11, 255, 0xee, 0xee, 0xee, 255]);
}

#[test]
fn a_bigtiff_written_by_tifffile_from_memory_matches_the_path_route() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/support/tifffile_lossless_jpeg/grey8_bigtiff.tif");
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"II\x2b\0");
    let (colour, _) = from_both(&bytes);
    assert_eq!(colour, ColorType::L8);
}

#[test]
fn a_classic_tiff_from_memory_is_unchanged() {
    let (colour, (width, height, pixels)) = from_both(&little_endian(false, true));
    assert_eq!((colour, width, height), (ColorType::L8, 16, 16));
    assert_eq!(&pixels[4 * 17..4 * 18], &[17, 17, 17, 255]);
    let (colour, (width, height, _)) = from_both(&little_endian(false, false));
    assert_eq!((colour, width, height), (ColorType::Rgb8, 4, 3));
}

#[test]
fn a_bigtiff_cut_after_its_header_is_refused_as_a_damaged_tiff_from_memory() {
    let bytes = &little_endian(true, true)[..16];
    for error in [
        decode_from_memory(bytes).unwrap_err(),
        read_header_from_memory(bytes).unwrap_err(),
    ] {
        assert!(
            matches!(error, ImageError::InvalidImageData { format, .. } if format.eq_ignore_ascii_case("tiff")),
            "{error:?}"
        );
    }
}
