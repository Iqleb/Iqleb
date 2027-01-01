use crate::common::write_file;
use std::path::{Path, PathBuf};

use iqleb_image::{encode_to_path, DecodedImage, ImageOptions};

#[path = "../../iqleb-image/tests/support/animation_fixtures.rs"]
#[allow(dead_code)]
pub(crate) mod animation_fixtures;
#[path = "../../iqleb-image/tests/support/icc_fixtures.rs"]
#[allow(dead_code)]
pub(crate) mod icc_fixtures;
#[path = "../../iqleb-image/tests/support/tiff_fixtures.rs"]
pub(crate) mod tiff_fixtures;

pub(super) fn flat(size: u32, colour: [u8; 4]) -> DecodedImage {
    let pixels = colour
        .iter()
        .copied()
        .cycle()
        .take((size * size * 4) as usize)
        .collect();
    DecodedImage::from_rgba8(size, size, pixels).expect("synthesise image")
}

pub(super) fn gradient(width: u32, height: u32) -> DecodedImage {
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
    DecodedImage::from_rgba8(width, height, pixels).expect("synthesise gradient")
}

pub(super) fn write_image(dir: &Path, name: &str, image: &DecodedImage) -> PathBuf {
    let path = dir.join(name);
    encode_to_path(&path, image, ImageOptions::default()).expect("write test image");
    path
}

pub(super) fn brightest_channel(path: &Path) -> usize {
    let (_, _, rgba) = iqleb_image::decode_from_path(path).unwrap().to_rgba8();
    (0..3).max_by_key(|&c| rgba[c]).unwrap()
}

pub(super) fn animated_gif(dir: &Path, name: &str) -> PathBuf {
    use image::codecs::gif::GifEncoder;
    use image::Frame;

    let path = dir.join(name);
    let file = std::fs::File::create(&path).expect("create gif");
    let mut encoder = GifEncoder::new(file);
    for colour in [[220, 30, 30, 255], [30, 220, 30, 255], [30, 30, 220, 255]] {
        let (w, h, pixels) = flat(8, colour).to_rgba8();
        let buffer = image::RgbaImage::from_raw(w, h, pixels).unwrap();
        encoder
            .encode_frame(Frame::new(buffer))
            .expect("encode frame");
    }
    drop(encoder);
    path
}

pub(super) fn multipage_tiff(dir: &Path, name: &str) -> PathBuf {
    write_file(dir, name, tiff_fixtures::multipage_tiff())
}
