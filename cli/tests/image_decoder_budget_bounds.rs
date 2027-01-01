#[cfg(target_os = "linux")]
use crate::common::iqleb;
use crate::common::{stderr_of, write_file};
use crate::image_other_decoder_limits::convert_to;
#[cfg(target_os = "linux")]
use image::Rgba;
use image::{DynamicImage, ImageBuffer, Rgb};
use iqleb_image::{DecodedImage, EncodeFormat, ImageOptions};
#[cfg(target_os = "linux")]
use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::{Command, Output};

fn tiff_of(image: DynamicImage) -> Vec<u8> {
    iqleb_image::encode_to_memory(
        EncodeFormat::Tiff,
        &DecodedImage::from_dynamic(image),
        ImageOptions::default(),
    )
    .unwrap()
}

pub(crate) fn striped_rgb16(side: u32) -> Vec<u8> {
    tiff_of(DynamicImage::ImageRgb16(ImageBuffer::from_pixel(
        side,
        side,
        Rgb([0x1234u16; 3]),
    )))
}

pub(crate) fn striped_rgb8(side: u32) -> Vec<u8> {
    tiff_of(DynamicImage::ImageRgb8(ImageBuffer::from_pixel(
        side,
        side,
        Rgb([7u8; 3]),
    )))
}

#[cfg(target_os = "linux")]
fn striped_rgba8(side: u32) -> Vec<u8> {
    tiff_of(DynamicImage::ImageRgba8(ImageBuffer::from_pixel(
        side,
        side,
        Rgba([7u8; 4]),
    )))
}

#[test]
fn a_small_budget_refuses_what_it_cannot_hold_and_the_advised_value_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "striped.tif", striped_rgb16(3000));
    for budget in ["128", "157"] {
        let refused = convert_to(&path, budget, "jpg");
        let message = stderr_of(&refused);
        assert_eq!(refused.status.code(), Some(1), "{budget}: {message}");
        assert!(
            message.contains("IQLEB_MEMORY_BUDGET_MB=158 or more would allow it"),
            "{budget}: {message}"
        );
    }
    let allowed = convert_to(&path, "158", "jpg");
    assert!(allowed.status.success(), "{}", stderr_of(&allowed));
}

#[cfg(target_os = "linux")]
fn convert_with_address_space(input: &Path, kilobytes: u64) -> Output {
    let program = iqleb();
    Command::new("sh")
        .arg("-c")
        .arg(format!("ulimit -v {kilobytes}; exec \"$0\" \"$@\""))
        .arg(program.get_program())
        .args(["convert", "--overwrite", "-o"])
        .arg(input.with_extension("jpg"))
        .arg(input)
        .output()
        .unwrap()
}

#[cfg(target_os = "linux")]
fn advised_kilobytes(message: &str) -> u64 {
    let (_, tail) = message
        .split_once("raising the address-space limit (ulimit -v) to ")
        .unwrap_or_else(|| panic!("no address-space advice: {message}"));
    tail.split_once(" KiB").unwrap().0.parse().unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn a_cut_address_space_refuses_cleanly_names_the_limit_and_the_advised_value_converts() {
    let dir = tempfile::tempdir().unwrap();
    let large = write_file(dir.path(), "large.tif", striped_rgba8(6000));
    let refused = convert_with_address_space(&large, 400_000);
    let message = stderr_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    assert!(
        message.contains("needs more memory to convert"),
        "{message}"
    );
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");
    let middle = write_file(dir.path(), "middle.tif", striped_rgba8(5000));
    let held_back = convert_with_address_space(&middle, 400_000);
    let message = stderr_of(&held_back);
    assert_eq!(held_back.status.code(), Some(1), "{message}");
    let advised = advised_kilobytes(&message);
    let converted = convert_with_address_space(&middle, advised);
    assert!(
        converted.status.success(),
        "{advised}: {}",
        stderr_of(&converted)
    );
    let one_short = convert_with_address_space(&middle, advised - 1);
    assert_eq!(
        one_short.status.code(),
        Some(1),
        "{}",
        stderr_of(&one_short)
    );
    let small = write_file(dir.path(), "small.tif", striped_rgba8(2000));
    let small_converted = convert_with_address_space(&small, 400_000);
    assert!(
        small_converted.status.success(),
        "{}",
        stderr_of(&small_converted)
    );
}
