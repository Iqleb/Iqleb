use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};

use super::read::Opened;
use crate::guard::{self, Decoding};
use crate::{DecodedImage, ImageError};

const HEADER_BYTES: usize = 40;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn rows(bytes: &[u8], offset: usize, stride: usize, height: usize) -> Option<&[u8]> {
    bytes.get(offset..offset.checked_add(stride.checked_mul(height)?)?)
}

pub(super) fn decode(opened: &Opened<'_>, bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let unsupported = |variant: String| ImageError::UnsupportedBmpVariant {
        path: opened.path.clone(),
        variant,
    };
    if bytes.len() < HEADER_BYTES {
        return Err(opened.damaged("an image is shorter than its bitmap header"));
    }
    let header_size = word(bytes, 0) as usize;
    if header_size < HEADER_BYTES {
        return Err(unsupported(format!("a {header_size}-byte bitmap header")));
    }
    let width = word(bytes, 4) as i32;
    let double_height = word(bytes, 8) as i32;
    if width <= 0 {
        return Err(opened.damaged("an image declares a negative or zero width"));
    }
    let (width, height) = (width.unsigned_abs(), double_height.unsigned_abs() / 2);
    let depth = usize::from(u16::from_le_bytes([bytes[14], bytes[15]]));
    let compression = word(bytes, 16);
    if compression != 0 {
        return Err(unsupported(format!("compression type {compression}")));
    }
    if !matches!(depth, 1 | 4 | 8 | 24 | 32) {
        return Err(unsupported(format!("{depth} bits per pixel")));
    }
    guard::check_in_house_decode(
        &opened.path,
        opened.format.label(),
        Decoding::Still(Some(ImageFormat::Bmp)),
        width,
        height,
        4,
    )?;
    let (columns, lines) = (width as usize, height as usize);
    let colours = if depth <= 8 {
        match word(bytes, 32) as usize {
            0 => 1 << depth,
            used => used.min(1 << depth),
        }
    } else {
        0
    };
    let palette = bytes
        .get(header_size..header_size + colours * 4)
        .ok_or_else(|| opened.damaged("an image is shorter than its colour table"))?;
    let pixel_offset = header_size + colours * 4;
    let stride = (columns * depth).div_ceil(32) * 4;
    let pixels = rows(bytes, pixel_offset, stride, lines)
        .ok_or_else(|| opened.damaged("an image is shorter than its pixel data"))?;
    let mask_stride = columns.div_ceil(32) * 4;
    let mask = rows(bytes, pixel_offset + stride * lines, mask_stride, lines);
    let has_alpha_channel =
        depth == 32 && pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0);
    let transparent = |line: usize, column: usize| {
        mask.is_some_and(|mask| mask[line * mask_stride + column / 8] >> (7 - column % 8) & 1 == 1)
    };
    let mut rgba = RgbaImage::new(width, height);
    let mut any_transparent = false;
    for (line, row) in pixels.chunks_exact(stride).enumerate() {
        let y = (lines - 1 - line) as u32;
        for column in 0..columns {
            let [blue, green, red, alpha] = match depth {
                32 => [
                    row[column * 4],
                    row[column * 4 + 1],
                    row[column * 4 + 2],
                    row[column * 4 + 3],
                ],
                24 => [
                    row[column * 3],
                    row[column * 3 + 1],
                    row[column * 3 + 2],
                    255,
                ],
                _ => {
                    let per_byte = 8 / depth;
                    let shift = 8 - depth * (column % per_byte + 1);
                    let index = usize::from(row[column / per_byte] >> shift) & ((1 << depth) - 1);
                    let colour = palette.get(index * 4..index * 4 + 3).unwrap_or(&[0, 0, 0]);
                    [colour[0], colour[1], colour[2], 255]
                }
            };
            let hidden = transparent(line, column);
            any_transparent |= hidden;
            let alpha = if has_alpha_channel {
                alpha
            } else if hidden {
                0
            } else {
                255
            };
            rgba.put_pixel(column as u32, y, image::Rgba([red, green, blue, alpha]));
        }
    }
    if depth == 32 || any_transparent {
        return Ok(DecodedImage::from_dynamic(DynamicImage::ImageRgba8(rgba)));
    }
    Ok(DecodedImage::from_dynamic(DynamicImage::ImageRgb8(
        RgbImage::from_fn(width, height, |x, y| {
            let [red, green, blue, _] = rgba.get_pixel(x, y).0;
            image::Rgb([red, green, blue])
        }),
    )))
}
