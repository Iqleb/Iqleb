use std::io::{Read, Seek};

use image::ImageFormat;

use super::{peek_head, BMP_FILE_HEADER, BMP_LONGEST_HEADER};
use crate::ImageError;

pub(super) fn check<R: Read + Seek>(
    reader: &mut R,
    source: &str,
    format: Option<ImageFormat>,
    invalid: &impl Fn(image::ImageError) -> ImageError,
) -> Result<(), ImageError> {
    if format != Some(ImageFormat::Bmp) {
        return Ok(());
    }
    let head = peek_head::<{ BMP_FILE_HEADER + BMP_LONGEST_HEADER }, _>(reader, source)?;
    match pixels_inside_tables(&head) {
        Some((offset, end)) => Err(invalid(crate::authored(
            ImageFormat::Bmp,
            format!("the pixel data starts at byte {offset}, inside the headers and colour table that end at byte {end}"),
        ))),
        None => Ok(()),
    }
}

fn pixels_inside_tables(head: &[u8]) -> Option<(u64, u64)> {
    let word = |at: usize, len: usize| {
        let bytes = head.get(at..at + len)?;
        Some(bytes.iter().rev().fold(0u64, |n, b| n << 8 | u64::from(*b)))
    };
    if !head.starts_with(b"BM") {
        return None;
    }
    let size = word(14, 4)?;
    if !matches!(size, 12 | 40 | 52 | 56 | 108 | 124) || head.len() < 14 + size as usize {
        return None;
    }
    let mut end = 14 + size;
    if size >= 40 && word(28, 2)? <= 8 {
        end += word(46, 4)? * 4;
    }
    let offset = word(10, 4)?;
    (offset < end).then_some((offset, end))
}
