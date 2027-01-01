use super::stream::COMPOSITED_FRAMES;
use super::*;
use crate::{encode_to_memory, encode_to_path, EncodeFormat, ImageOptions};
use image::metadata::Orientation;
use std::fs::File;

mod apng;
mod basic;
mod ceiling;
mod count;
mod webp;

pub(super) fn flat(size: u32, colour: [u8; 4]) -> DecodedImage {
    let pixels = colour
        .iter()
        .copied()
        .cycle()
        .take((size * size * 4) as usize)
        .collect();
    DecodedImage::from_rgba8(size, size, pixels).unwrap()
}

pub(super) fn animated_gif(dir: &Path) -> std::path::PathBuf {
    use image::codecs::gif::GifEncoder;
    use image::Frame;

    let path = dir.join("anim.gif");
    let file = File::create(&path).unwrap();
    let mut encoder = GifEncoder::new(file);
    for colour in [[220, 30, 30, 255], [30, 220, 30, 255], [30, 30, 220, 255]] {
        let (w, h, pixels) = flat(8, colour).to_rgba8();
        let buffer = image::RgbaImage::from_raw(w, h, pixels).unwrap();
        encoder.encode_frame(Frame::new(buffer)).unwrap();
    }
    drop(encoder);
    path
}

pub(super) fn moving_squares(flags: [u8; 4]) -> Vec<fixture::WebpFrame> {
    (0..4)
        .map(|i| {
            (
                4 + 14 * i,
                4 + 14 * i,
                16,
                [220, 40, 40, 255],
                flags[i as usize],
            )
        })
        .collect()
}

pub(super) fn webp_frames(bytes: Vec<u8>) -> Vec<Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    let path = write_webp(dir.path(), &bytes);
    let mut decoded = Vec::new();
    decode_frames(&path, |frame| {
        decoded.push(frame.unwrap().to_rgba8().2);
        true
    })
    .unwrap();
    decoded
}

pub(super) fn still_side(format: EncodeFormat) -> u32 {
    if format == EncodeFormat::Icns {
        16
    } else {
        8
    }
}

pub(super) fn still(dir: &Path, format: EncodeFormat) -> std::path::PathBuf {
    let path = dir.join(format!("still.{}", format.extension()));
    let side = still_side(format);
    let bytes = encode_to_memory(
        format,
        &flat(side, [10, 20, 30, 255]),
        ImageOptions::default(),
    )
    .unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

pub(super) fn write_webp(dir: &Path, bytes: &[u8]) -> std::path::PathBuf {
    write_named(dir, "anim.webp", bytes)
}

pub(super) fn gif_with_tiny_frames(side: u16, frames: u16) -> Vec<u8> {
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&side.to_le_bytes());
    gif.extend_from_slice(&side.to_le_bytes());
    gif.extend_from_slice(&[0xf0, 0, 0, 0, 0, 0, 255, 255, 255]);
    for i in 0..frames {
        gif.extend_from_slice(&[0x21, 0xf9, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x2c]);
        gif.extend_from_slice(&(i % side).to_le_bytes());
        gif.extend_from_slice(&[0, 0, 1, 0, 1, 0, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00]);
    }
    gif.push(0x3b);
    gif
}

pub(super) fn write_named(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub(super) fn write_png(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    write_named(dir, name, bytes)
}
