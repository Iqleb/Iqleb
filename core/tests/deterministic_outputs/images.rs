use crate::support::{assert_all_deterministic, assert_deterministic};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

fn frame(side: u32, shift: u32) -> image::RgbaImage {
    image::RgbaImage::from_fn(side, side, |x, y| {
        image::Rgba([
            ((x * 4 + shift) % 256) as u8,
            ((y * 4) % 256) as u8,
            ((x * y) % 256) as u8,
            if x < side / 4 { 128 } else { 255 },
        ])
    })
}

fn still(dir: &Path) -> PathBuf {
    let path = dir.join("still.png");
    frame(64, 0).save(&path).unwrap();
    path
}

fn animation(dir: &Path) -> PathBuf {
    let path = dir.join("moving.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
    for shift in [0, 80, 160] {
        encoder
            .encode_frame(image::Frame::new(frame(32, shift)))
            .unwrap();
    }
    drop(encoder);
    path
}

fn still_and_animation_are_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    assert_all_deterministic(&[still(dir.path()), animation(dir.path())], to);
}

fn picture_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    assert_deterministic(&still(dir.path()), to);
}

#[test]
fn png_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Png);
}

#[test]
fn jpeg_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Jpeg);
}

#[test]
fn bmp_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Bmp);
}

#[test]
fn tiff_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Tiff);
}

#[test]
fn webp_writer_is_deterministic() {
    still_and_animation_are_deterministic(OutputFormat::Webp);
}

#[test]
fn gif_writer_is_deterministic() {
    still_and_animation_are_deterministic(OutputFormat::Gif);
}

#[test]
fn tga_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Tga);
}

#[test]
fn pnm_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Pnm);
}

#[test]
fn qoi_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Qoi);
}

#[test]
fn ico_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Ico);
}

#[test]
fn icns_writer_is_deterministic() {
    picture_is_deterministic(OutputFormat::Icns);
}
