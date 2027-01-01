#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

use std::io::Cursor;
use std::path::Path;

use iqleb_image::{
    decode_failure_text, decode_from_memory, decode_from_path, read_header_from_memory,
    read_header_from_path, DecodedImage, EncodeFormat, ImageError, ImageOptions,
};
use tiff::decoder::Decoder;
use tiff::encoder::{colortype::Gray8, Compression, TiffEncoder};
use tiff::tags::Tag;

const TRUNCATED: &str = "the file is truncated or empty";

fn picture(side: u32) -> DecodedImage {
    let pixels = (0..side * side)
        .flat_map(|index| {
            let (x, y) = (index % side, index / side);
            [
                (x * 255 / side) as u8,
                (y * 255 / side) as u8,
                (x * y % 251) as u8,
                255,
            ]
        })
        .collect();
    DecodedImage::from_rgba8(side, side, pixels).unwrap()
}

fn encoded(format: EncodeFormat, side: u32) -> Vec<u8> {
    iqleb_image::encode_to_memory(format, &picture(side), ImageOptions::default()).unwrap()
}

fn failure_text(error: &ImageError) -> String {
    match error {
        ImageError::InvalidImage { source, .. } | ImageError::InvalidImageData { source, .. } => {
            decode_failure_text(source)
        }
        other => other.to_string(),
    }
}

fn path_refusals(dir: &Path, extension: &str, bytes: &[u8]) -> Vec<String> {
    let path = dir.join(format!("cut.{extension}"));
    std::fs::write(&path, bytes).unwrap();
    [
        decode_from_path(&path).map(drop),
        read_header_from_path(&path).map(drop),
    ]
    .into_iter()
    .filter_map(|result| result.err().map(|error| failure_text(&error)))
    .collect()
}

fn memory_refusals(bytes: &[u8]) -> Vec<String> {
    [
        decode_from_memory(bytes).map(drop),
        read_header_from_memory(bytes).map(drop),
    ]
    .into_iter()
    .filter_map(|result| result.err().map(|error| failure_text(&error)))
    .collect()
}

fn lzw_strip(side: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out)
        .unwrap()
        .with_compression(Compression::Lzw);
    let pixels: Vec<u8> = (0..side * side)
        .map(|index| (index.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let mut image = encoder.new_image::<Gray8>(side, side).unwrap();
    image.rows_per_strip(side).unwrap();
    image.write_data(&pixels).unwrap();
    let bytes = out.into_inner();
    let mut decoder = Decoder::new(Cursor::new(&bytes)).unwrap();
    let start = decoder.get_tag_u64_vec(Tag::StripOffsets).unwrap()[0] as usize;
    let count = decoder.get_tag_u64_vec(Tag::StripByteCounts).unwrap()[0] as usize;
    bytes[start..start + count].to_vec()
}

fn lzw_strips(side: u32, rows: u32) -> Vec<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut out)
        .unwrap()
        .with_compression(Compression::Lzw);
    let pixels: Vec<u8> = (0..side * side)
        .map(|index| (index.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let mut image = encoder.new_image::<Gray8>(side, side).unwrap();
    image.rows_per_strip(rows).unwrap();
    image.write_data(&pixels).unwrap();
    let bytes = out.into_inner();
    let mut decoder = Decoder::new(Cursor::new(&bytes)).unwrap();
    let starts = decoder.get_tag_u64_vec(Tag::StripOffsets).unwrap();
    let counts = decoder.get_tag_u64_vec(Tag::StripByteCounts).unwrap();
    starts
        .iter()
        .zip(&counts)
        .map(|(start, count)| bytes[*start as usize..(*start + *count) as usize].to_vec())
        .collect()
}

fn multi_strip_lzw_tiff(side: u32, rows: u32, strips: &[Vec<u8>]) -> Vec<u8> {
    let count = strips.len() as u32;
    let first = 8 + 2 + 9 * 12 + 4 + 8 * count;
    let mut offsets = Vec::new();
    let mut next = first;
    for strip in strips {
        offsets.push(next);
        next += strip.len() as u32;
    }
    let spill = 8 + 2 + 9 * 12 + 4;
    let entries: [(u16, u16, u32, u32); 9] = [
        (256, 4, 1, side),
        (257, 4, 1, side),
        (258, 3, 1, 8),
        (259, 3, 1, 5),
        (262, 3, 1, 1),
        (273, 4, count, spill),
        (277, 3, 1, 1),
        (278, 4, 1, rows),
        (279, 4, count, spill + 4 * count),
    ];
    let mut bytes = b"II\x2a\0\x08\0\0\0".to_vec();
    bytes.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, number, value) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(number.to_le_bytes());
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(offsets.iter().flat_map(|offset| offset.to_le_bytes()));
    bytes.extend(
        strips
            .iter()
            .flat_map(|strip| (strip.len() as u32).to_le_bytes()),
    );
    bytes.extend(strips.concat());
    bytes
}

fn lzw_tiff(side: u32, strip: Vec<u8>) -> Vec<u8> {
    let page = tiff_fixtures::Page::new(
        side,
        side,
        strip,
        &[(258, &[8]), (259, &[5]), (262, &[1]), (277, &[1])],
    );
    tiff_fixtures::build(&[page]).0
}

fn assert_truncated(texts: &[String]) {
    assert!(!texts.is_empty());
    for text in texts {
        assert!(text.contains("truncated"), "{text}");
        assert!(!text.contains("Not enough bytes"), "{text}");
        assert!(!text.contains("Unexpected End of File"), "{text}");
        assert!(!text.contains('\\'), "{text}");
    }
}

#[test]
fn a_jpeg_cut_inside_its_header_tables_says_the_file_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = encoded(EncodeFormat::Jpeg, 64);
    let scan = jpeg
        .windows(2)
        .position(|pair| pair == [0xff, 0xda])
        .unwrap();
    assert!(scan > 600, "{scan}");
    for cut in [300, 600] {
        assert_truncated(&path_refusals(dir.path(), "jpg", &jpeg[..cut]));
        assert_truncated(&memory_refusals(&jpeg[..cut]));
    }
}

#[test]
fn a_gif_cut_at_half_and_inside_its_last_block_says_the_file_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let gif = encoded(EncodeFormat::Gif, 32);
    for cut in [gif.len() / 2, gif.len() - 12] {
        assert_truncated(&path_refusals(dir.path(), "gif", &gif[..cut]));
        assert_truncated(&memory_refusals(&gif[..cut]));
    }
}

#[test]
fn an_lzw_tiff_cut_inside_its_strip_says_the_file_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let strip = lzw_strip(32);
    let tiff = lzw_tiff(32, strip);
    assert_eq!(
        path_refusals(dir.path(), "tif", &tiff),
        Vec::<String>::new()
    );
    for cut in [tiff.len() / 2, tiff.len() - 16] {
        let texts = path_refusals(dir.path(), "tif", &tiff[..cut]);
        assert!(!texts.is_empty());
        for text in texts {
            assert_eq!(text, TRUNCATED);
        }
    }
}

#[test]
fn a_damaged_but_complete_lzw_tiff_keeps_the_decoders_wording() {
    let dir = tempfile::tempdir().unwrap();
    let tiff = lzw_tiff(32, vec![0xff; lzw_strip(32).len()]);
    for text in path_refusals(dir.path(), "tif", &tiff) {
        assert!(text.contains("invalid code"), "{text}");
    }
}

#[test]
fn a_damaged_but_complete_jpeg_or_gif_keeps_the_decoders_wording() {
    let mut jpeg = encoded(EncodeFormat::Jpeg, 64);
    let table = jpeg
        .windows(2)
        .position(|pair| pair == [0xff, 0xc4])
        .unwrap();
    jpeg[table + 5..table + 25].fill(0xff);
    let mut gif = encoded(EncodeFormat::Gif, 32);
    let end = gif.len() - 8;
    gif[end - 64..end].fill(0xff);
    for bytes in [jpeg, gif] {
        let texts = memory_refusals(&bytes);
        assert!(!texts.is_empty());
        for text in texts {
            assert!(!text.contains("truncated"), "{text}");
        }
    }
}

#[test]
fn no_cut_point_of_a_small_jpeg_or_gif_prints_a_byte_count_or_a_backslash() {
    for bytes in [
        encoded(EncodeFormat::Jpeg, 16),
        encoded(EncodeFormat::Gif, 16),
    ] {
        for cut in 0..bytes.len() {
            let refusals = memory_refusals(&bytes[..cut]);
            if refusals.is_empty() {
                let [cut_picture, whole_picture] = [&bytes[..cut], &bytes[..]]
                    .map(|bytes| decode_from_memory(bytes).unwrap().to_rgba8());
                assert!(cut_picture == whole_picture, "{cut}");
            }
            for text in refusals {
                assert!(!text.contains('\\'), "{cut}: {text}");
                assert!(!text.contains("bytes"), "{cut}: {text}");
                assert!(!text.contains("Unexpected End of File"), "{cut}: {text}");
            }
        }
    }
}

#[test]
fn a_webp_cut_short_of_its_riff_size_says_the_file_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let webp = encoded(EncodeFormat::Webp, 32);
    assert!(path_refusals(dir.path(), "webp", &webp).is_empty());
    for cut in 0..webp.len() - 4 {
        let texts = path_refusals(dir.path(), "webp", &webp[..cut]);
        assert!(!texts.is_empty(), "{cut}");
        for text in texts {
            assert!(text.contains("truncated"), "{cut}: {text}");
        }
    }
}

#[test]
fn a_damaged_but_complete_webp_keeps_the_decoders_wording() {
    let dir = tempfile::tempdir().unwrap();
    let mut webp = encoded(EncodeFormat::Webp, 32);
    let end = webp.len();
    webp[end / 2..end].fill(0xff);
    let texts = path_refusals(dir.path(), "webp", &webp);
    assert!(!texts.is_empty());
    for text in texts {
        assert!(!text.contains("truncated"), "{text}");
    }
}

#[test]
fn a_multi_strip_lzw_tiff_cut_inside_its_last_or_a_middle_strip_says_the_file_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let strips = lzw_strips(32, 8);
    assert!(strips.len() >= 4 && strips.iter().all(|strip| strip.len() > 32));
    let tiff = multi_strip_lzw_tiff(32, 8, &strips);
    assert!(path_refusals(dir.path(), "tif", &tiff).is_empty());
    let last = tiff.len() - strips[strips.len() - 1].len() / 2;
    let middle = tiff.len() - strips[2..].iter().map(Vec::len).sum::<usize>() + strips[2].len() / 2;
    for cut in [last, middle] {
        let texts = path_refusals(dir.path(), "tif", &tiff[..cut]);
        assert!(!texts.is_empty(), "{cut}");
        for text in texts {
            assert_eq!(text, TRUNCATED, "{cut}");
        }
    }
}
