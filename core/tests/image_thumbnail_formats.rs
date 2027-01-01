use crate::common::options::options_for;
use image::{GenericImageView, Rgb, RgbImage};
use iqleb_core::{convert, image_thumbnail, OutputFormat, THUMBNAIL_MAX_SIDE};
use iqleb_image::DECODE_EXTENSIONS;
use std::path::{Path, PathBuf};

const SIDE: u32 = 1024;

fn written_as(source: &Path, extension: &str) -> PathBuf {
    let output = source.with_file_name(format!("picture.{extension}"));
    if extension == "pbm" {
        let mut bytes = format!("P4\n{SIDE} {SIDE}\n").into_bytes();
        bytes.resize(bytes.len() + (SIDE as usize / 8) * SIDE as usize, 0);
        std::fs::write(&output, bytes).unwrap();
        return output;
    }
    let encoder = match extension {
        "jpeg" | "jfif" => "jpg",
        "tif" => "tiff",
        other => other,
    };
    let options = options_for(OutputFormat::from_extension(encoder).unwrap());
    convert(source, &output, &options, |_| {}).unwrap();
    output
}

#[test]
fn every_readable_picture_format_gets_a_thumbnail_inside_the_bound() {
    let dir = tempfile::tempdir().unwrap();
    let source = |name: &str, side: u32| {
        let path = dir.path().join(name);
        RgbImage::from_pixel(side, side, Rgb([40, 90, 160]))
            .save(&path)
            .unwrap();
        path
    };
    let large = source("large.png", SIDE);
    let icon = source("icon.png", 256);
    for extension in DECODE_EXTENSIONS {
        let is_icon = matches!(*extension, "ico" | "icns");
        let picture = written_as(if is_icon { &icon } else { &large }, extension);
        let thumbnail = image::load_from_memory(&image_thumbnail(&picture).unwrap()).unwrap();
        let (width, height) = thumbnail.dimensions();
        assert!(
            width <= THUMBNAIL_MAX_SIDE && height <= THUMBNAIL_MAX_SIDE,
            ".{extension} {width}x{height}"
        );
        if !is_icon {
            assert_eq!(
                (width, height),
                (THUMBNAIL_MAX_SIDE, THUMBNAIL_MAX_SIDE),
                ".{extension}"
            );
        }
    }
}
