use std::io::{Read, Write};

use iqleb_core::font::{read_font, write_font, Font, FontError, FontFormat, FontLimits};

use super::support::{directory, tables};
use super::synthetic::{build, simple_bytes, square};

fn base128(out: &mut Vec<u8>, value: u32) {
    let mut groups = vec![(value & 0x7F) as u8];
    let mut rest = value >> 7;
    while rest != 0 {
        groups.push((rest & 0x7F) as u8 | 0x80);
        rest >>= 7;
    }
    groups.reverse();
    out.extend_from_slice(&groups);
}

fn with_transformed_hmtx(font: &Font, flags: u8, metrics: usize, lsb: &[i16]) -> Vec<u8> {
    let woff2 = write_font(font, FontFormat::Woff2).unwrap();
    let (entries, stream_at) = directory(&woff2);
    let compressed = u32::from_be_bytes(woff2[20..24].try_into().unwrap()) as usize;
    let mut stream = Vec::new();
    brotli::Decompressor::new(&woff2[stream_at..stream_at + compressed], 4096)
        .read_to_end(&mut stream)
        .unwrap();
    let mut directory_bytes = Vec::new();
    let mut new_stream = Vec::new();
    let mut cursor = 0;
    for entry in &entries {
        let size = entry.transformed.unwrap_or(entry.original) as usize;
        let slice = &stream[cursor..cursor + size];
        cursor += size;
        if &entry.tag == b"hmtx" {
            let original = font.table(b"hmtx").unwrap();
            let mut data = vec![flags];
            for glyph in 0..metrics {
                data.extend_from_slice(&original[4 * glyph..4 * glyph + 2]);
            }
            if flags & 1 == 0 {
                for value in &lsb[..metrics] {
                    data.extend_from_slice(&value.to_be_bytes());
                }
            }
            if flags & 2 == 0 {
                for value in &lsb[metrics..] {
                    data.extend_from_slice(&value.to_be_bytes());
                }
            }
            directory_bytes.push(0x40 | 3);
            base128(&mut directory_bytes, original.len() as u32);
            base128(&mut directory_bytes, data.len() as u32);
            new_stream.extend_from_slice(&data);
        } else {
            directory_bytes.push(entry.flags);
            if entry.flags & 0x3F == 63 {
                directory_bytes.extend_from_slice(&entry.tag);
            }
            base128(&mut directory_bytes, entry.original);
            if let Some(transformed) = entry.transformed {
                base128(&mut directory_bytes, transformed);
            }
            new_stream.extend_from_slice(slice);
        }
    }
    let mut packed = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::new(&mut packed, 4096, 5, 22);
        writer.write_all(&new_stream).unwrap();
    }
    let mut out = woff2[..48].to_vec();
    out.extend_from_slice(&directory_bytes);
    out.extend_from_slice(&packed);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    let total = out.len() as u32;
    out[8..12].copy_from_slice(&total.to_be_bytes());
    out[20..24].copy_from_slice(&(packed.len() as u32).to_be_bytes());
    out[28..48].fill(0);
    out
}

fn font(glyphs: usize, metrics: usize) -> Font {
    let glyphs: Vec<_> = (0..glyphs)
        .map(|index| simple_bytes(&square(100 + index as i32, &[], false)))
        .collect();
    build(&glyphs, true, metrics)
}

#[test]
fn a_transformed_hmtx_is_rebuilt_from_the_glyph_boxes_for_every_flag_combination() {
    let font = font(9, 4);
    let lsb = vec![0_i16; 9];
    for flags in [1_u8, 2, 3] {
        let wrapped = with_transformed_hmtx(&font, flags, 4, &lsb);
        let (_, restored) = read_font(&wrapped, &FontLimits::default()).unwrap();
        assert_eq!(
            restored.table(b"hmtx"),
            font.table(b"hmtx"),
            "flags {flags}"
        );
        assert_eq!(tables(&restored), tables(&font), "flags {flags}");
    }
}

#[test]
fn a_transformed_hmtx_with_no_omitted_array_or_a_reserved_bit_is_damage() {
    let font = font(9, 4);
    let lsb = vec![0_i16; 9];
    for flags in [0_u8, 4, 0x80] {
        let wrapped = with_transformed_hmtx(&font, flags, 4, &lsb);
        match read_font(&wrapped, &FontLimits::default()) {
            Err(FontError::Damaged(reason)) => assert!(reason.contains("hmtx"), "{reason}"),
            other => panic!("flags {flags}: {other:?}"),
        }
    }
}

#[test]
fn a_transformed_hmtx_that_disagrees_with_its_directory_size_is_damage() {
    let font = font(9, 4);
    let mut lsb = vec![0_i16; 9];
    lsb.push(5);
    let wrapped = with_transformed_hmtx(&font, 0b01, 4, &lsb);
    assert!(read_font(&wrapped, &FontLimits::default()).is_err());
}
