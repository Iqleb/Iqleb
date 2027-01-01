use std::io::Cursor;
use std::path::Path;
use std::process::Command;

use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use iqleb_core::{convert, ConvertOptions, OutputFormat};

use super::tool::run_tool;

const SIDE: u32 = 32;
const PRINT_PIXELS: &str = "
import sys
from PIL import Image
picture = Image.open(sys.argv[1])
print(picture.width, picture.height, picture.convert('RGBA').tobytes().hex())
";

fn sixteen_colours() -> DynamicImage {
    RgbImage::from_fn(SIDE, SIDE, |x, y| {
        let step = |value: u32| (value * 60) as u8;
        Rgb([step(x / 8), step(y / 8), step((x / 8 + y / 8) % 4)])
    })
    .into()
}

fn one_colour() -> DynamicImage {
    RgbImage::from_pixel(SIDE, SIDE, Rgb([200, 60, 20])).into()
}

fn see_through() -> DynamicImage {
    RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        Rgba([(x * 8) as u8, (y * 8) as u8, 90, (x * 5 + y * 3) as u8])
    })
    .into()
}

pub(super) fn png_bytes() -> Vec<u8> {
    let mut png = Cursor::new(Vec::new());
    sixteen_colours()
        .write_to(&mut png, ImageFormat::Png)
        .expect("encode the PNG");
    png.into_inner()
}

fn pillow_pixels(path: &Path) -> (String, Vec<u8>) {
    let printed = run_tool(Command::new("python3").args(["-c", PRINT_PIXELS]).arg(path));
    let (size, pixels) = printed.trim().rsplit_once(' ').expect("a size and pixels");
    let bytes = pixels
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    (size.to_owned(), bytes)
}

fn largest_difference(source: &DynamicImage, to: OutputFormat) -> u8 {
    let directory = tempfile::tempdir().expect("tempdir");
    let input = directory.path().join(if to == OutputFormat::Png {
        "source.tiff"
    } else {
        "source.png"
    });
    source.save(&input).expect("save the source");
    let output = directory
        .path()
        .join("output")
        .with_extension(to.extension());
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    convert(&input, &output, &options, |_| {}).expect("the picture converts");
    let (size, pixels) = pillow_pixels(&output);
    assert_eq!(size, format!("{SIDE} {SIDE}"), "{to:?}");
    let expected = source.to_rgba8().into_raw();
    assert_eq!(pixels.len(), expected.len(), "{to:?}");
    pixels
        .iter()
        .zip(&expected)
        .map(|(actual, expected)| actual.abs_diff(*expected))
        .max()
        .expect("pixels")
}

#[test]
#[ignore]
fn pillow_reads_the_exact_pixels_of_an_opaque_picture() {
    for to in [
        OutputFormat::Png,
        OutputFormat::Bmp,
        OutputFormat::Tiff,
        OutputFormat::Webp,
        OutputFormat::Gif,
        OutputFormat::Tga,
        OutputFormat::Pnm,
        OutputFormat::Qoi,
        OutputFormat::Ico,
        OutputFormat::Icns,
    ] {
        for picture in [sixteen_colours(), one_colour()] {
            assert_eq!(largest_difference(&picture, to), 0, "{to:?}");
        }
    }
}

#[test]
#[ignore]
fn pillow_reads_the_exact_pixels_and_transparency_of_a_see_through_picture() {
    for to in [
        OutputFormat::Png,
        OutputFormat::Bmp,
        OutputFormat::Tiff,
        OutputFormat::Webp,
        OutputFormat::Tga,
        OutputFormat::Qoi,
        OutputFormat::Ico,
        OutputFormat::Icns,
    ] {
        assert_eq!(largest_difference(&see_through(), to), 0, "{to:?}");
    }
}

#[test]
#[ignore]
fn pillow_reads_a_jpeg_close_to_its_source() {
    let difference = largest_difference(&sixteen_colours(), OutputFormat::Jpeg);
    assert!(difference < 60, "{difference}");
}
