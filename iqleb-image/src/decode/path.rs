use std::path::Path;
use std::sync::atomic::Ordering;

use super::open::{invalid_file, open_path_as};
use super::DecodedImage;
use crate::guard;
use crate::resolution::read_resolution_as;
use crate::{DecodeFormat, ImageError};

pub fn decode_from_path(path: &Path) -> Result<DecodedImage, ImageError> {
    if crate::svg::is_svg(path) {
        return crate::svg::decode_path(path);
    }
    if crate::psd::is_psd(path) {
        return crate::psd::decode_path(path);
    }
    if crate::raw_preview::is_raw(path) {
        return crate::raw_preview::decode_path(path);
    }
    decode_path_as(path, DecodeFormat::from_path(path)?)
}

pub fn decode_for_inspection(
    path: &Path,
    frame: Option<usize>,
) -> Result<DecodedImage, ImageError> {
    if crate::svg::is_svg(path) || crate::psd::is_psd(path) || crate::raw_preview::is_raw(path) {
        super::inspect::single_frame(path, frame)?;
        return crate::decode_from_path(path);
    }
    let format = DecodeFormat::from_path(path)?;
    match frame {
        Some(index) if format != DecodeFormat::Jpeg || index != 0 => {
            crate::frames::decode_frame(path, index)
        }
        _ => decode_path_checking(path, format, false),
    }
}

pub(crate) fn decode_path_as(
    path: &Path,
    format: DecodeFormat,
) -> Result<DecodedImage, ImageError> {
    decode_path_checking(path, format, true)
}

fn decode_path_checking(
    path: &Path,
    format: DecodeFormat,
    pixels: bool,
) -> Result<DecodedImage, ImageError> {
    if format == DecodeFormat::Tiff {
        return crate::tiff_pages::decode_page(path, 0);
    }
    if format == DecodeFormat::Qoi {
        return crate::qoi::decode_path(path);
    }
    if format.is_icon() {
        return crate::icon::decode_frame(path, format, 0);
    }
    let (reader, source, format, trailing, strays) = open_path_as(path, format)?;
    let (image, icc, orientation, camera_data) = guard::decode_with(
        reader,
        &source,
        invalid_file(&source, format),
        trailing.orientation,
        pixels,
    )?;
    let resolution = read_resolution_as(path, format, 0).map(|found| found.oriented(orientation));
    Ok(DecodedImage::from_dynamic(image)
        .with_icc_profile(icc)
        .with_resolution(resolution)
        .with_camera_data(camera_data || trailing.camera_data)
        .with_skipped_gif_bytes(strays.load(Ordering::Relaxed)))
}
