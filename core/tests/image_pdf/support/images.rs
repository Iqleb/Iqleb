use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, Rgb, RgbImage};

pub(crate) fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub(crate) fn encoded(image: &DynamicImage, format: image::ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), format)
        .unwrap();
    bytes
}

pub(crate) fn gradient(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x * 37) as u8, (y * 53) as u8, (x + y) as u8])
    }))
}

pub(crate) fn with_png_density(png: &[u8], dots_per_metre: u32) -> Vec<u8> {
    let mut data = dots_per_metre.to_be_bytes().to_vec();
    data.extend(dots_per_metre.to_be_bytes());
    data.push(1);
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend(b"pHYs");
    chunk.extend(&data);
    let mut crc = flate2::Crc::new();
    crc.update(b"pHYs");
    crc.update(&data);
    chunk.extend(crc.sum().to_be_bytes());
    [&png[..33], &chunk, &png[33..]].concat()
}

pub(crate) fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".iqleb-tmp"))
        .collect()
}
