use super::*;
use crate::check_target_dimensions;
use crate::decode::{decode_from_memory, decode_from_path};
use crate::PngPreset;
use image::codecs::jpeg::JpegEncoder;
use image::DynamicImage;
mod bmp;
mod float;
mod gif;
mod jpeg;
mod options;
mod png;
mod tiff_output;
mod webp;

pub(super) fn test_image() -> DecodedImage {
    let mut pixels = Vec::new();
    for y in 0..4u32 {
        for x in 0..4u32 {
            pixels.extend_from_slice(&[
                (x * 60) as u8,
                (y * 60) as u8,
                (x * 40 + y * 30) as u8,
                255,
            ]);
        }
    }
    DecodedImage::from_rgba8(4, 4, pixels).unwrap()
}

pub(super) fn smooth_image(width: u32, height: u32) -> DecodedImage {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[
                (x * 255 / width) as u8,
                (y * 255 / height) as u8,
                ((x + y) * 255 / (width + height)) as u8,
                255,
            ]);
        }
    }
    DecodedImage::from_rgba8(width, height, pixels).unwrap()
}

pub(super) fn rgba(image: &DecodedImage) -> (u32, u32, Vec<u8>) {
    image.to_rgba8()
}

pub(super) fn encode_decode(
    format: EncodeFormat,
    image: &DecodedImage,
    options: ImageOptions,
) -> DecodedImage {
    let bytes = encode_to_memory(format, image, options).unwrap();
    decode_from_memory(&bytes).unwrap()
}
