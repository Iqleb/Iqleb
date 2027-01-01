use image::{DynamicImage, RgbImage, RgbaImage};

use super::read::Opened;
use crate::{DecodedImage, ImageError};

const MAX_RUN: usize = 130;

fn unpack(data: &[u8], at: &mut usize, want: usize) -> Option<Vec<u8>> {
    let mut plane = Vec::new();
    while plane.len() < want {
        let tag = *data.get(*at)?;
        *at += 1;
        if tag < 0x80 {
            let run = usize::from(tag) + 1;
            plane.extend_from_slice(data.get(*at..*at + run)?);
            *at += run;
        } else {
            let value = *data.get(*at)?;
            *at += 1;
            plane.extend(std::iter::repeat_n(
                value,
                (usize::from(tag) - 0x80 + 3).min(MAX_RUN),
            ));
        }
    }
    (plane.len() == want).then_some(plane)
}

pub(super) fn decode(
    opened: &Opened<'_>,
    data: &[u8],
    mask: Option<&[u8]>,
    side: u32,
    skip: usize,
) -> Result<DecodedImage, ImageError> {
    let count = side as usize * side as usize;
    let damaged = || opened.damaged("an image's run-length data is damaged");
    let mut at = skip;
    let mut planes = Vec::new();
    for _ in 0..3 {
        planes.push(unpack(data, &mut at, count).ok_or_else(damaged)?);
    }
    if mask.is_some_and(|mask| mask.len() != count) {
        return Err(opened.damaged("an image's transparency mask has the wrong size"));
    }
    let colour = |x: u32, y: u32| {
        let at = (y * side + x) as usize;
        [planes[0][at], planes[1][at], planes[2][at]]
    };
    let image = match mask {
        Some(mask) => DynamicImage::ImageRgba8(RgbaImage::from_fn(side, side, |x, y| {
            let [red, green, blue] = colour(x, y);
            image::Rgba([red, green, blue, mask[(y * side + x) as usize]])
        })),
        None => DynamicImage::ImageRgb8(RgbImage::from_fn(side, side, |x, y| {
            image::Rgb(colour(x, y))
        })),
    };
    Ok(DecodedImage::from_dynamic(image))
}
