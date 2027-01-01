use crate::common::options::options_for as to;
use iqleb_core::{allowed_outputs, convert, InputFormat, OutputFormat};
use std::path::{Path, PathBuf};

use super::{psd_builder, raw_builder};
use crate::image_pdf::support::pdf_reader;

const SIDE: u32 = 32;

const RASTERS: [(InputFormat, OutputFormat); 11] = [
    (InputFormat::Png, OutputFormat::Png),
    (InputFormat::Jpeg, OutputFormat::Jpeg),
    (InputFormat::Bmp, OutputFormat::Bmp),
    (InputFormat::Tiff, OutputFormat::Tiff),
    (InputFormat::Webp, OutputFormat::Webp),
    (InputFormat::Gif, OutputFormat::Gif),
    (InputFormat::Tga, OutputFormat::Tga),
    (InputFormat::Pnm, OutputFormat::Pnm),
    (InputFormat::Qoi, OutputFormat::Qoi),
    (InputFormat::Ico, OutputFormat::Ico),
    (InputFormat::Icns, OutputFormat::Icns),
];

fn gradient_png(dir: &Path) -> PathBuf {
    let pixels = (0..SIDE * SIDE)
        .flat_map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            [(x * 8) as u8, (y * 8) as u8, ((x + y) * 4) as u8, 255]
        })
        .collect();
    let image = iqleb_image::DecodedImage::from_rgba8(SIDE, SIDE, pixels).unwrap();
    let path = dir.join("gradient.png");
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default()).unwrap();
    path
}

fn tolerance(output: OutputFormat) -> u8 {
    match output {
        OutputFormat::Jpeg => 40,
        OutputFormat::Webp | OutputFormat::Gif => 24,
        _ => 0,
    }
}

fn every_route_round_trips(input: InputFormat, source: &Path) {
    let dir = source.parent().unwrap();
    let reference = dir.join("reference.png");
    convert(source, &reference, &to(OutputFormat::Png), |_| {}).unwrap();
    let (width, height, expected) = iqleb_image::decode_from_path(&reference)
        .unwrap()
        .to_rgba8();
    for &output in allowed_outputs(input) {
        let made = dir.join(format!("made.{}", output.extension()));
        convert(source, &made, &to(output), |_| {})
            .unwrap_or_else(|error| panic!("{input} -> {output}: {error}"));
        if output == OutputFormat::Pdf {
            let pdf = pdf_reader::Parsed::read(&made);
            let pages = pdf.pages();
            assert_eq!(pages.len(), 1, "{input} -> PDF");
            let image = pdf.dictionary(pages[0].image);
            assert!(
                image.contains(&format!("/Width {width} /Height {height} ")),
                "{input} -> PDF: {image}"
            );
            continue;
        }
        let (read_width, read_height, read) =
            iqleb_image::decode_from_path(&made).unwrap().to_rgba8();
        assert_eq!(
            (read_width, read_height),
            (width, height),
            "{input} -> {output}"
        );
        let worst = read
            .iter()
            .zip(&expected)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(
            worst <= tolerance(output),
            "{input} -> {output}: a channel is off by {worst}"
        );
    }
}

#[test]
fn every_raster_route_round_trips_to_the_source_pixels() {
    for (input, written_as) in RASTERS {
        let dir = tempfile::tempdir().unwrap();
        let source = dir
            .path()
            .join(format!("source.{}", written_as.extension()));
        convert(&gradient_png(dir.path()), &source, &to(written_as), |_| {}).unwrap();
        every_route_round_trips(input, &source);
    }
}

#[test]
fn every_photoshop_route_round_trips_to_the_composite_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let plane = (0..SIDE * SIDE).map(|i| (i % 251) as u8);
    let planes: Vec<u8> = plane
        .clone()
        .chain(plane.clone().rev())
        .chain(plane)
        .collect();
    let source = psd_builder::Psd::rgb(SIDE, SIDE, &planes).write(&dir, "source.psd");
    every_route_round_trips(InputFormat::Psd, &source);
}

#[test]
fn every_camera_raw_route_round_trips_to_the_preview_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let raw = raw_builder::Raw {
        sensor: Some((SIDE, SIDE)),
        ..raw_builder::Raw::new(vec![raw_builder::jpeg(SIDE, SIDE, 5)])
    };
    let source = dir.path().join("source.dng");
    std::fs::write(&source, raw.bytes()).unwrap();
    every_route_round_trips(InputFormat::Raw, &source);
}
