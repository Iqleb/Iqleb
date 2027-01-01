use super::*;
use fixture::Page;
use std::io::Cursor;
use tiff::encoder::{colortype::Gray8, Compression, TiffEncoder};

fn write(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.tif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn lsb_first(bytes: Vec<u8>) -> Vec<u8> {
    with_fill_order_2(bytes, true)
}

fn with_fill_order_2(mut bytes: Vec<u8>, reverse: bool) -> Vec<u8> {
    let mut decoder = Decoder::new(Cursor::new(bytes.clone())).unwrap();
    loop {
        let counts = decoder.get_tag_u64_vec(Tag::StripByteCounts).unwrap();
        let offsets = decoder.get_tag_u64_vec(Tag::StripOffsets).unwrap();
        for (offset, count) in offsets.into_iter().zip(counts) {
            for byte in &mut bytes[offset as usize..(offset + count) as usize] {
                if reverse {
                    *byte = byte.reverse_bits();
                }
            }
        }
        let ifd = decoder.ifd_pointer().unwrap().0 as usize;
        let entries = u16::from_le_bytes([bytes[ifd], bytes[ifd + 1]]) as usize;
        for entry in (0..entries).map(|index| ifd + 2 + index * 12) {
            if bytes[entry..entry + 2] == 266u16.to_le_bytes() {
                bytes[entry + 8..entry + 10].copy_from_slice(&2u16.to_le_bytes());
            }
        }
        if !decoder.more_images() {
            return bytes;
        }
        decoder.next_image().unwrap();
    }
}

fn msb_page(width: u32, height: u32, pixels: Vec<u8>, tags: &[(u16, &[u16])]) -> Page {
    let mut all = vec![(266, &[1u16][..])];
    all.extend_from_slice(tags);
    Page::new(width, height, pixels, &all)
}

fn bilevel_raw() -> Page {
    msb_page(
        16,
        2,
        vec![0b1010_0101, 0xf0, 0x0f, 0x3c],
        &[(258, &[1]), (262, &[1])],
    )
}

fn grey_raw() -> Page {
    msb_page(
        4,
        2,
        vec![1, 2, 3, 0x81, 0x10, 0x7e, 0xff, 0x55],
        &[(258, &[8]), (262, &[1])],
    )
}

fn bilevel_g4() -> Page {
    msb_page(
        8,
        2,
        vec![0x26, 0xb0, 0x5f, 0x00, 0x10, 0x01],
        &[(258, &[1]), (259, &[4]), (262, &[1])],
    )
}

fn jpeg_grey() -> Page {
    let pixels: Vec<u8> = (0..256).map(|index| (index * 7 % 256) as u8).collect();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100)
        .encode(&pixels, 16, 16, image::ExtendedColorType::L8)
        .unwrap();
    msb_page(16, 16, jpeg, &[(258, &[8]), (259, &[7]), (262, &[1])])
}

fn compressed_grey(compression: Compression) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out)
        .unwrap()
        .with_compression(compression);
    let mut image = encoder.new_image::<Gray8>(16, 4).unwrap();
    image.encoder().write_tag(Tag::FillOrder, 1u16).unwrap();
    let pixels: Vec<u8> = (0..64).map(|index| (index * 7 % 5 * 50) as u8).collect();
    image.write_data(&pixels).unwrap();
    out.into_inner()
}

fn assert_same_pixels(msb: &[u8], lsb: &[u8], pages: usize) {
    let (_msb_dir, msb_path) = write(msb);
    let (_lsb_dir, lsb_path) = write(lsb);
    assert_eq!(page_count(&lsb_path).unwrap(), pages);
    for index in 0..pages {
        let expected = decode_page(&msb_path, index).unwrap().to_rgba8();
        let actual = decode_page(&lsb_path, index).unwrap().to_rgba8();
        assert!(actual == expected, "page {index} differs from FillOrder 1");
    }
}

fn tiled(fill_order: u16, reverse: bool, counts: [u32; 2], offsets: [u32; 2]) -> Vec<u8> {
    let tiles: Vec<u8> = (0..512).map(|index| (index * 37 % 251) as u8).collect();
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    out.extend(
        tiles
            .iter()
            .map(|byte| if reverse { byte.reverse_bits() } else { *byte }),
    );
    let arrays_at = out.len() as u32;
    for value in offsets.into_iter().chain(counts) {
        out.extend_from_slice(&value.to_le_bytes());
    }
    let entries: [(u16, u16, u32, u32); 11] = [
        (256, 4, 1, 32),
        (257, 4, 1, 16),
        (258, 3, 1, 8),
        (259, 3, 1, 1),
        (262, 3, 1, 1),
        (266, 3, 1, u32::from(fill_order)),
        (322, 4, 1, 16),
        (323, 4, 1, 16),
        (324, 4, 2, arrays_at),
        (325, 4, 2, arrays_at + 8),
        (277, 3, 1, 1),
    ];
    fixture::with_directory(out, entries.to_vec())
}

#[test]
fn uncompressed_strips_with_fill_order_2_decode_like_fill_order_1() {
    for page in [bilevel_raw(), grey_raw()] {
        let msb = fixture::build(&[page]).0;
        assert_same_pixels(&msb, &lsb_first(msb.clone()), 1);
    }
}

#[test]
fn compressed_strips_with_fill_order_2_decode_like_fill_order_1() {
    for compression in [
        Compression::Lzw,
        Compression::Deflate(Default::default()),
        Compression::Packbits,
    ] {
        let msb = compressed_grey(compression);
        assert_same_pixels(&msb, &lsb_first(msb.clone()), 1);
    }
}

#[test]
fn jpeg_strips_with_fill_order_2_are_not_bit_reversed() {
    let msb = fixture::build(&[jpeg_grey()]).0;
    assert_same_pixels(&msb, &with_fill_order_2(msb.clone(), false), 1);
}

#[test]
fn ccitt_group_4_with_fill_order_2_decodes_like_fill_order_1() {
    let msb = fixture::build(&[bilevel_g4()]).0;
    let (_dir, path) = write(&msb);
    let (_, _, rgba) = decode_page(&path, 0).unwrap().to_rgba8();
    let luma: Vec<u8> = rgba.chunks(4).map(|pixel| pixel[0]).collect();
    assert_eq!(luma, [[255, 255, 255, 0, 0, 0, 255, 255]; 2].concat());
    assert_same_pixels(&msb, &lsb_first(msb.clone()), 1);
}

#[test]
fn every_page_of_a_multi_page_file_honours_fill_order_2() {
    let msb = fixture::build(&[bilevel_raw(), bilevel_g4(), grey_raw()]).0;
    assert_same_pixels(&msb, &lsb_first(msb.clone()), 3);
}

#[test]
fn tiles_with_fill_order_2_decode_like_fill_order_1() {
    let offsets = [8, 8 + 256];
    let msb = tiled(1, false, [256, 256], offsets);
    let lsb = tiled(2, true, [256, 256], offsets);
    assert_same_pixels(&msb, &lsb, 1);
}

#[test]
fn hostile_fill_order_2_offsets_and_counts_are_errors_not_panics() {
    for (counts, offsets) in [
        ([u32::MAX, u32::MAX], [8, 8 + 256]),
        ([256, 256], [u32::MAX, u32::MAX - 100]),
        ([u32::MAX, 0], [8, 8]),
        ([256, 256], [8, 8]),
    ] {
        let (_dir, path) = write(&tiled(2, true, counts, offsets));
        let _ = decode_page(&path, 0);
    }
}

#[test]
fn in_memory_decoding_refuses_fill_order_2_by_name() {
    let msb = fixture::build(&[grey_raw()]).0;
    assert!(crate::decode_from_memory(&msb).is_ok());
    let error = crate::decode_from_memory(&lsb_first(msb)).unwrap_err();
    assert!(
        matches!(&error, ImageError::UnsupportedTiffPage { variant, .. } if variant.contains("FillOrder 2")),
        "{error}"
    );
}
