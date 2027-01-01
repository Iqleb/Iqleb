use std::io::{self, Read, Seek, SeekFrom};

use image::{DynamicImage, ImageBuffer};

use super::sections::{Layout, Mode};
use crate::guard::{MAX_BUDGET_DECODE_ALLOC_BYTES, MAX_IMAGE_DIMENSION};

const MAX_DECODED_BYTES: usize = MAX_BUDGET_DECODE_ALLOC_BYTES as usize;
const MAX_ROW_COUNT_BYTES: usize = 5 * 4 * MAX_IMAGE_DIMENSION as usize;
const MAX_PACKED_ROW_BYTES: usize = 4 * MAX_IMAGE_DIMENSION as usize;

pub(super) enum Failure {
    Damaged(String),
    Unreadable(String),
    Unsupported(String),
}

fn damaged(reason: impl Into<String>) -> Failure {
    Failure::Damaged(reason.into())
}

fn ends_early(error: io::Error) -> Failure {
    if error.kind() == io::ErrorKind::UnexpectedEof {
        damaged("its image data ends early")
    } else {
        Failure::Unreadable(format!("its image data could not be read: {error}"))
    }
}

pub(super) fn read_planes(
    reader: &mut (impl Read + Seek),
    layout: &Layout,
) -> Result<Vec<u8>, Failure> {
    let header = &layout.header;
    let row_bytes = header.width as usize * header.sample_bytes() as usize;
    let rows = header.height as usize * usize::from(layout.needed_channels());
    let mut planes = vec![0u8; (row_bytes * rows).min(MAX_DECODED_BYTES)];
    let mut compression = [0u8; 2];
    reader.read_exact(&mut compression).map_err(ends_early)?;
    let remaining = layout.file_length - layout.data_start - 2;
    match u16::from_be_bytes(compression) {
        0 => {
            reader.read_exact(&mut planes).map_err(ends_early)?;
        }
        1 => unpack_rows(reader, layout, remaining, row_bytes, &mut planes)?,
        method @ (2 | 3) => {
            let mut inflated = flate2::read::ZlibDecoder::new(reader.take(remaining));
            inflated
                .read_exact(&mut planes)
                .map_err(|_| damaged("its ZIP image data is damaged or ends early"))?;
            if method == 3 {
                undo_prediction(&mut planes, row_bytes, header.wide);
            }
        }
        other => {
            return Err(Failure::Unsupported(format!(
                "its image data uses compression {other}, which Photoshop does not define"
            )))
        }
    }
    Ok(planes)
}

fn unpack_rows(
    reader: &mut (impl Read + Seek),
    layout: &Layout,
    remaining: u64,
    row_bytes: usize,
    planes: &mut [u8],
) -> Result<(), Failure> {
    let header = &layout.header;
    let count_bytes: usize = if header.large { 4 } else { 2 };
    let table = u64::from(header.channels) * u64::from(header.height) * count_bytes as u64;
    if table > remaining {
        return Err(damaged(
            "its row length table runs past the end of the file",
        ));
    }
    let mut counts = vec![0u8; (planes.len() / row_bytes * count_bytes).min(MAX_ROW_COUNT_BYTES)];
    reader.read_exact(&mut counts).map_err(ends_early)?;
    reader
        .seek(SeekFrom::Current((table - counts.len() as u64) as i64))
        .map_err(ends_early)?;
    let mut budget = remaining - table;
    for (count, row) in counts
        .chunks_exact(count_bytes)
        .zip(planes.chunks_exact_mut(row_bytes))
    {
        let count = count.iter().fold(0u64, |sum, &b| sum << 8 | u64::from(b));
        if count > budget {
            return Err(damaged("a compressed row runs past the end of the file"));
        }
        if count > MAX_PACKED_ROW_BYTES as u64 {
            return Err(damaged(
                "a compressed row is longer than any row width allows",
            ));
        }
        budget -= count;
        let mut packed = vec![0u8; (count as usize).min(MAX_PACKED_ROW_BYTES)];
        reader.read_exact(&mut packed).map_err(ends_early)?;
        if !unpack(&packed, row) {
            return Err(damaged(
                "a compressed row does not decode to the image width",
            ));
        }
    }
    Ok(())
}

fn unpack(mut packed: &[u8], row: &mut [u8]) -> bool {
    let mut at = 0;
    while let [code, rest @ ..] = packed {
        let code = *code as i8;
        if code >= 0 {
            let length = code as usize + 1;
            if rest.len() < length || at + length > row.len() {
                return false;
            }
            row[at..at + length].copy_from_slice(&rest[..length]);
            at += length;
            packed = &rest[length..];
        } else if code == i8::MIN {
            packed = rest;
        } else {
            let length = (1 - i16::from(code)) as usize;
            let [value, rest @ ..] = rest else {
                return false;
            };
            if at + length > row.len() {
                return false;
            }
            row[at..at + length].fill(*value);
            at += length;
            packed = rest;
        }
    }
    at == row.len()
}

fn undo_prediction(planes: &mut [u8], row_bytes: usize, wide: bool) {
    for row in planes.chunks_exact_mut(row_bytes) {
        if wide {
            let mut previous = 0u16;
            for pair in row.as_chunks_mut::<2>().0 {
                previous = previous.wrapping_add(u16::from_be_bytes([pair[0], pair[1]]));
                pair.copy_from_slice(&previous.to_be_bytes());
            }
        } else {
            for at in 1..row.len() {
                row[at] = row[at].wrapping_add(row[at - 1]);
            }
        }
    }
}

pub(super) fn compose(layout: &Layout, planes: Vec<u8>) -> DynamicImage {
    let header = &layout.header;
    let (width, height) = (header.width, header.height);
    let pixels = width as usize * height as usize;
    let wide = header.wide;
    let max = if wide { u32::from(u16::MAX) } else { 255 };
    let sample = |channel: usize, pixel: usize| -> u32 {
        let at = channel * pixels + pixel;
        if wide {
            u32::from(u16::from_be_bytes([planes[at * 2], planes[at * 2 + 1]]))
        } else {
            u32::from(planes[at])
        }
    };
    let colours = usize::from(header.mode.colours());
    let out_channels = layout.color().channel_count() as usize;
    let mut out: Vec<u16> = Vec::with_capacity((pixels * out_channels).min(MAX_DECODED_BYTES / 2));
    let mut stored = [0u32; 5];
    for pixel in 0..pixels {
        for (channel, value) in stored
            .iter_mut()
            .enumerate()
            .take(usize::from(layout.needed_channels()))
        {
            *value = sample(channel, pixel);
        }
        if layout.alpha {
            let alpha = stored[colours];
            unmatte(&mut stored[..colours], alpha, max);
        }
        match header.mode {
            Mode::Grey | Mode::Rgb => out.extend(stored[..colours].iter().map(|&v| v as u16)),
            Mode::Cmyk => out.extend(stored[..3].iter().map(|&v| (v * stored[3] / max) as u16)),
            Mode::Indexed => {
                let palette = layout.palette.as_deref().unwrap_or(&[0; 768]);
                let index = stored[0] as usize;
                out.extend([0, 256, 512].map(|offset| u16::from(palette[offset + index])));
                if let Some(transparent) = layout.transparent_index {
                    out.push(if index == usize::from(transparent) {
                        0
                    } else {
                        255
                    });
                }
            }
        }
        if layout.alpha {
            out.push(stored[colours] as u16);
        }
    }
    let fits = "the buffer holds width × height × channels samples";
    if wide {
        return match out_channels {
            1 => DynamicImage::ImageLuma16(ImageBuffer::from_raw(width, height, out).expect(fits)),
            2 => DynamicImage::ImageLumaA16(ImageBuffer::from_raw(width, height, out).expect(fits)),
            3 => DynamicImage::ImageRgb16(ImageBuffer::from_raw(width, height, out).expect(fits)),
            _ => DynamicImage::ImageRgba16(ImageBuffer::from_raw(width, height, out).expect(fits)),
        };
    }
    let out: Vec<u8> = out.into_iter().map(|v| v as u8).collect();
    match out_channels {
        1 => DynamicImage::ImageLuma8(ImageBuffer::from_raw(width, height, out).expect(fits)),
        2 => DynamicImage::ImageLumaA8(ImageBuffer::from_raw(width, height, out).expect(fits)),
        3 => DynamicImage::ImageRgb8(ImageBuffer::from_raw(width, height, out).expect(fits)),
        _ => DynamicImage::ImageRgba8(ImageBuffer::from_raw(width, height, out).expect(fits)),
    }
}

fn unmatte(colours: &mut [u32], alpha: u32, max: u32) {
    if alpha == 0 || alpha == max {
        return;
    }
    for value in colours {
        let blended = i64::from(*value) - i64::from(max - alpha);
        *value = (blended.max(0) * i64::from(max) / i64::from(alpha)).min(i64::from(max)) as u32;
    }
}
