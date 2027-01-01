#[path = "../../../iqleb-image/tests/support/animation_fixtures.rs"]
#[allow(dead_code)]
pub(crate) mod animation_fixtures;
#[path = "../../../iqleb-image/tests/support/icc_fixtures.rs"]
#[allow(dead_code)]
pub(crate) mod icc_fixtures;
#[path = "../../../iqleb-image/tests/support/multi_scan_fixtures.rs"]
#[allow(dead_code)]
pub(crate) mod multi_scan_fixtures;
#[path = "../../../iqleb-image/tests/support/psd_builder.rs"]
#[allow(dead_code)]
pub(crate) mod psd_builder;
#[path = "../../../iqleb-image/tests/support/raw_builder.rs"]
#[allow(dead_code)]
pub(crate) mod raw_builder;
#[path = "../../../iqleb-image/tests/support/tiff_fixtures.rs"]
pub(crate) mod tiff_fixtures;
#[path = "../../../iqleb-image/tests/support/tiff_walk_fixtures.rs"]
mod tiff_walk_fixtures;
pub(super) use crate::common::write_file as write_tiff_fixture;
use std::path::Path;

mod camera_data;
mod colour;
mod conversion;
mod damaged;
mod damaged_icc_pdf;
mod frames;
mod gif_no_image;
mod gif_stray_bytes;
mod icon_loss_notes;
mod icons;
mod inspected_transparency;
mod matrix_routes;
mod png_checksum;
mod psd_icons;
mod small_rasters;
mod svg;
mod svg_size;
mod tiff_every_page;
mod transparency;
mod webp_limits;

pub(super) fn make_test_image(dir: &Path) -> std::path::PathBuf {
    let mut pixels = Vec::new();
    for y in 0u32..4 {
        for x in 0u32..4 {
            pixels.extend_from_slice(&[
                (x * 60) as u8,
                (y * 60) as u8,
                (x * 40 + y * 30) as u8,
                255,
            ]);
        }
    }
    let image = iqleb_image::DecodedImage::from_rgba8(4, 4, pixels).expect("synthesise test image");
    let path = dir.join("photo.png");
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default())
        .expect("encode test image");
    path
}

pub(crate) fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    [
        (data.len() as u32).to_be_bytes().as_slice(),
        kind,
        data,
        &crc.sum().to_be_bytes(),
    ]
    .concat()
}
