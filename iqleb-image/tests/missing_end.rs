#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;
#[path = "../src/fixtures.rs"]
#[allow(dead_code)]
mod fixtures;
#[path = "support/gif_fixtures.rs"]
mod gif_fixtures;

use std::io::Cursor;

use gif_fixtures::failure_text;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use iqleb_image::{
    decode_frames, decode_from_memory, decode_from_path, frame_count, read_header_from_memory,
    read_header_from_path, ImageError,
};

const TRUNCATED: &str = "the file is truncated or empty";
const IEND: usize = 12;

fn tile(width: u32, height: u32) -> DynamicImage {
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            (x * 61 + y) as u8,
            (y * 97 + x) as u8,
            255 - (x * 40) as u8,
            (200 + y) as u8,
        ])
    })
    .into()
}

fn encoded(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn colour_types(base: &DynamicImage) -> Vec<DynamicImage> {
    vec![
        base.to_luma8().into(),
        base.to_luma_alpha8().into(),
        base.to_rgb8().into(),
        base.to_rgba8().into(),
        base.to_luma16().into(),
        base.to_luma_alpha16().into(),
        base.to_rgb16().into(),
        base.to_rgba16().into(),
    ]
}

fn pixels(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    decode_from_memory(bytes).unwrap().to_rgba8()
}

fn on_disk(extension: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("cut.{extension}"));
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn assert_reads_as(extension: &str, cut: &[u8], whole: &[u8]) {
    let expected = pixels(whole);
    assert_eq!(pixels(cut), expected, "memory");
    let (_dir, path) = on_disk(extension, cut);
    assert_eq!(
        decode_from_path(&path).unwrap().to_rgba8(),
        expected,
        "path"
    );
    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (expected.0, expected.1));
    let header = read_header_from_memory(cut).unwrap();
    assert_eq!((header.width, header.height), (expected.0, expected.1));
}

fn assert_refused(extension: &str, cut: &[u8]) {
    let error = decode_from_memory(cut).unwrap_err();
    assert_eq!(failure_text(&error), TRUNCATED, "memory: {error}");
    let (_dir, path) = on_disk(extension, cut);
    let error = decode_from_path(&path).unwrap_err();
    assert_eq!(failure_text(&error), TRUNCATED, "path: {error}");
}

fn idat_end(png: &[u8]) -> usize {
    png.len() - IEND
}

fn last_idat_start(png: &[u8]) -> usize {
    png.windows(4).rposition(|w| w == b"IDAT").unwrap() - 4
}

#[test]
fn the_issues_png_without_iend_converts() {
    let whole = encoded(&DynamicImage::new_rgb8(3, 2), ImageFormat::Png);
    assert_reads_as("png", &whole[..idat_end(&whole)], &whole);
}

#[test]
fn the_issues_bmp_without_last_row_padding_converts() {
    let whole = encoded(&DynamicImage::new_rgb8(3, 2), ImageFormat::Bmp);
    assert_reads_as("bmp", &whole[..whole.len() - 1], &whole);
}

#[test]
fn a_png_of_every_colour_type_without_iend_converts() {
    for image in colour_types(&tile(9, 7)) {
        let whole = encoded(&image, ImageFormat::Png);
        for kept in 0..IEND {
            let cut = &whole[..idat_end(&whole) + kept];
            assert_reads_as("png", cut, &whole);
        }
    }
}

#[test]
fn a_png_with_several_idat_chunks_without_iend_converts() {
    let whole = fixtures::split_idat(&encoded(&tile(64, 48), ImageFormat::Png), 100);
    assert!(whole.windows(4).filter(|w| w == b"IDAT").count() > 3);
    assert_reads_as("png", &whole[..idat_end(&whole)], &whole);
}

#[test]
fn a_palette_png_without_iend_converts() {
    let whole = fixtures::indexed_png(4, &[[1, 2, 3, 255], [9, 8, 7, 255]], &[0, 1, 1, 0]);
    assert_reads_as("png", &whole[..idat_end(&whole)], &whole);
}

#[test]
fn an_interlaced_png_without_iend_converts() {
    let whole = fixtures::interlaced_gray_png(37, 29);
    assert_reads_as("png", &whole[..idat_end(&whole)], &whole);
}

#[test]
fn an_animated_png_without_iend_keeps_every_frame() {
    for whole in [
        animation_fixtures::apng(),
        animation_fixtures::apng_wide(
            3,
            2,
            6,
            &[
                ([0, 0, 3, 2], 0, 0, [1000, 2000, 3000, 65535]),
                ([0, 0, 3, 2], 0, 0, [4000, 5000, 6000, 65535]),
            ],
        ),
    ] {
        let cut = &whole[..idat_end(&whole)];
        let (_dir, path) = on_disk("png", cut);
        let (_whole_dir, whole_path) = on_disk("png", &whole);
        let collect = |path: &std::path::Path| {
            let mut frames = Vec::new();
            decode_frames(path, |frame| {
                frames.push(frame.unwrap().to_rgba8());
                true
            })
            .unwrap();
            frames
        };
        assert!(collect(&whole_path).len() > 1);
        assert_eq!(collect(&path), collect(&whole_path));
        assert_eq!(
            frame_count(&path).unwrap(),
            frame_count(&whole_path).unwrap()
        );
    }
}

#[test]
fn a_bmp_missing_only_its_last_row_padding_converts() {
    let padding_of = |bmp: &[u8], width: u32, bytes: usize| {
        (bmp.len() - pixel_offset(bmp)) / 5 - width as usize * bytes
    };
    for width in 1..=4 {
        let image = tile(width, 5);
        for image in [image.to_rgb8().into(), image.to_luma8().into()] {
            let whole = encoded(&image, ImageFormat::Bmp);
            let padding = padding_of(&whole, width, image.color().bytes_per_pixel() as usize);
            for missing in 1..=padding {
                assert_reads_as("bmp", &whole[..whole.len() - missing], &whole);
            }
        }
    }
}

fn pixel_offset(bmp: &[u8]) -> usize {
    u32::from_le_bytes(bmp[10..14].try_into().unwrap()) as usize
}

fn top_down(bmp: &[u8]) -> Vec<u8> {
    let offset = pixel_offset(bmp);
    let height = i32::from_le_bytes(bmp[22..26].try_into().unwrap());
    let row = (bmp.len() - offset) / height as usize;
    let mut flipped = bmp[..offset].to_vec();
    flipped[22..26].copy_from_slice(&(-height).to_le_bytes());
    for rows in bmp[offset..].chunks(row).rev() {
        flipped.extend_from_slice(rows);
    }
    flipped
}

#[test]
fn a_top_down_bmp_missing_its_last_row_padding_converts() {
    let whole = top_down(&encoded(&tile(5, 4).to_rgb8().into(), ImageFormat::Bmp));
    assert_reads_as("bmp", &whole[..whole.len() - 1], &whole);
}

#[test]
fn a_png_cut_inside_its_pixel_data_stays_refused() {
    for image in colour_types(&tile(40, 30)) {
        let whole = encoded(&image, ImageFormat::Png);
        let idat = last_idat_start(&whole);
        for cut in [
            idat_end(&whole) - 4,
            idat_end(&whole) - 5,
            (idat + idat_end(&whole)) / 2,
            idat + 9,
        ] {
            assert_refused("png", &whole[..cut]);
        }
    }
}

#[test]
fn a_png_cut_between_idat_chunks_stays_refused() {
    let whole = fixtures::split_idat(&encoded(&tile(64, 48), ImageFormat::Png), 100);
    let second = whole.windows(4).position(|w| w == b"IDAT").unwrap() + 4 + 100 + 4;
    assert_refused("png", &whole[..second]);
    assert_refused("png", &whole[..second + 10]);
    let interlaced = fixtures::interlaced_gray_png(37, 29);
    assert_refused("png", &interlaced[..idat_end(&interlaced) - 5]);
}

#[test]
fn a_png_cut_inside_its_header_stays_refused() {
    let whole = encoded(&tile(8, 8), ImageFormat::Png);
    for cut in [12, 20, 25, 29, 33] {
        assert_refused("png", &whole[..cut]);
    }
}

#[test]
fn a_png_ending_in_something_other_than_iend_stays_refused() {
    let whole = encoded(&tile(8, 8), ImageFormat::Png);
    let mut other = whole[..idat_end(&whole)].to_vec();
    other.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'X']);
    assert_refused("png", &other);
}

#[test]
fn a_bmp_missing_a_pixel_byte_stays_refused() {
    for width in 1..=3 {
        let whole = encoded(&tile(width, 5).to_rgb8().into(), ImageFormat::Bmp);
        let padding = (whole.len() - pixel_offset(&whole)) / 5 - width as usize * 3;
        for cut in [
            whole.len() - padding - 1,
            whole.len() - padding - 4,
            whole.len() / 2,
            pixel_offset(&whole),
            30,
        ] {
            assert_refused("bmp", &whole[..cut]);
        }
    }
    let whole = top_down(&encoded(&tile(5, 4).to_rgb8().into(), ImageFormat::Bmp));
    assert_refused("bmp", &whole[..whole.len() - 2]);
}

fn rle8(rows: &[&[u8]]) -> Vec<u8> {
    let palette: Vec<u8> = (0..=255).flat_map(|i| [i, 255 - i, i / 2, 0]).collect();
    let mut data = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let last = u8::from(index + 1 == rows.len());
        data.extend_from_slice(&[row.len() as u8, row[0], 0, last]);
    }
    let offset = 54 + palette.len();
    let mut bmp = b"BM".to_vec();
    bmp.extend_from_slice(&((offset + data.len()) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&(offset as u32).to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&5u32.to_le_bytes());
    bmp.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&8u16.to_le_bytes());
    bmp.extend_from_slice(&1u32.to_le_bytes());
    bmp.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 8]);
    bmp.extend_from_slice(&256u32.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&palette);
    bmp.extend_from_slice(&data);
    bmp
}

#[test]
fn an_rle_bmp_cut_before_its_end_of_bitmap_stays_refused() {
    let whole = rle8(&[&[5; 5], &[9; 5]]);
    assert!(decode_from_memory(&whole).is_ok());
    for missing in 1..=4 {
        assert_refused("bmp", &whole[..whole.len() - missing]);
    }
}

fn dib_bmp(header: usize, bits: u16, compression: u32, width: u32, height: u32) -> Vec<u8> {
    let masks = if compression == 3 { 12 } else { 0 };
    let row = (width as usize * bits as usize).div_ceil(32) * 4;
    let offset = 14 + header + masks;
    let mut bmp = b"BM".to_vec();
    bmp.extend_from_slice(&((offset + row * height as usize) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&(offset as u32).to_le_bytes());
    bmp.extend_from_slice(&(header as u32).to_le_bytes());
    bmp.extend_from_slice(&width.to_le_bytes());
    bmp.extend_from_slice(&height.to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&bits.to_le_bytes());
    bmp.extend_from_slice(&compression.to_le_bytes());
    bmp.resize(14 + header, 0);
    if compression == 3 {
        for mask in [0xf800u32, 0x07e0, 0x001f] {
            bmp.extend_from_slice(&mask.to_le_bytes());
        }
    }
    bmp.extend((0..row * height as usize).map(|i| (i as u8).wrapping_mul(37)));
    bmp
}

#[test]
fn a_bitfields_bmp_missing_its_last_row_padding_converts() {
    let whole = dib_bmp(40, 16, 3, 3, 4);
    for missing in 1..=2 {
        assert_reads_as("bmp", &whole[..whole.len() - missing], &whole);
    }
}

#[test]
fn a_bmp_with_a_v4_or_v5_header_missing_its_last_row_padding_converts() {
    for header in [108, 124] {
        let whole = dib_bmp(header, 24, 0, 3, 4);
        assert_reads_as("bmp", &whole[..whole.len() - 1], &whole);
    }
}

#[test]
fn an_os2_bmp_missing_its_last_row_padding_stays_refused() {
    let mut whole = b"BM".to_vec();
    whole.extend_from_slice(&(26u32 + 8).to_le_bytes());
    whole.extend_from_slice(&[0; 4]);
    whole.extend_from_slice(&26u32.to_le_bytes());
    whole.extend_from_slice(&12u32.to_le_bytes());
    for field in [1u16, 2, 1, 24] {
        whole.extend_from_slice(&field.to_le_bytes());
    }
    whole.extend((0..8).map(|i| i * 30));
    assert!(decode_from_memory(&whole).is_ok());
    assert_refused("bmp", &whole[..whole.len() - 1]);
}

#[test]
fn a_png_without_iend_and_with_a_damaged_zlib_stream_is_worded_as_truncated() {
    let whole = fixtures::indexed_png(4, &[[1, 2, 3, 255], [9, 8, 7, 255]], &[0, 1, 1, 0]);
    let start = last_idat_start(&whole);
    let mut data = whole[start + 8..idat_end(&whole) - 4].to_vec();
    data[0] ^= 0xff;
    let damaged = [&whole[..start], &fixtures::png_chunk(b"IDAT", &data)[..]].concat();
    let (_dir, path) = on_disk("png", &damaged);
    let error = decode_from_path(&path).unwrap_err();
    assert_eq!(failure_text(&error), TRUNCATED, "{error}");
}

#[test]
fn a_bmp_declaring_more_rows_than_a_u64_can_count_is_not_called_truncated() {
    let mut bmp = b"BM".to_vec();
    bmp.extend_from_slice(&[0; 8]);
    bmp.extend_from_slice(&36u32.to_le_bytes());
    for field in [40u32, 2_082_408_385, i32::MIN as u32] {
        bmp.extend_from_slice(&field.to_le_bytes());
    }
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&33u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(bmp.len(), 34);
    let error = decode_from_memory(&bmp).unwrap_err();
    assert!(matches!(error, ImageError::AxisTooLarge { .. }), "{error}");
    let (_dir, path) = on_disk("bmp", &bmp);
    let error = decode_from_path(&path).unwrap_err();
    assert!(matches!(error, ImageError::AxisTooLarge { .. }), "{error}");
}
