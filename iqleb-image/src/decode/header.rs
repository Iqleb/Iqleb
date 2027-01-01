use super::open::{invalid_data, invalid_file, open_memory, open_path_as, MEMORY_SOURCE};
use crate::guard::{self, ImageHeader};
use crate::{DecodeFormat, ImageError};
use std::path::Path;

pub fn read_header_from_path(path: &Path) -> Result<ImageHeader, ImageError> {
    if crate::svg::is_svg(path) {
        return crate::svg::header_path(path);
    }
    if crate::psd::is_psd(path) {
        return crate::psd::header_path(path);
    }
    if crate::raw_preview::is_raw(path) {
        return crate::raw_preview::header_path(path);
    }
    read_header_path_as(path, DecodeFormat::from_path(path)?)
}

pub(crate) fn read_header_path_as(
    path: &Path,
    format: DecodeFormat,
) -> Result<ImageHeader, ImageError> {
    if format == DecodeFormat::Tiff {
        return crate::tiff_pages::header(path);
    }
    if format == DecodeFormat::Qoi {
        return crate::qoi::header_path(path);
    }
    if format.is_icon() {
        return crate::icon::header(path, format);
    }
    let (reader, source, format, trailing, _) = open_path_as(path, format)?;
    guard::read_header_with(
        reader,
        &source,
        invalid_file(&source, format),
        trailing.orientation,
        true,
    )
    .map(|(header, ..)| header)
}

pub fn read_header_from_memory(bytes: &[u8]) -> Result<ImageHeader, ImageError> {
    if crate::qoi::matches_signature(bytes) {
        return crate::qoi::header_memory(bytes);
    }
    if let Some(format) = crate::icon::matches_signature(bytes) {
        return crate::icon::header_memory(bytes, format);
    }
    let (reader, format, trailing) = open_memory(bytes)?;
    guard::read_header_with(
        reader,
        MEMORY_SOURCE,
        invalid_data(format),
        trailing.orientation,
        true,
    )
    .map(|(header, ..)| header)
}
