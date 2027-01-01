use std::fs::File;
use std::io::Cursor;
use std::path::Path;

use image::ImageReader;

use crate::decode::{color_type_from, HeaderSummary};
use crate::guard::{self, ImageHeader};
use crate::jpeg_segments::{self, Marker};
use crate::{DecodeFormat, DecodedImage, ImageError, RawPreview};

mod cr3;
mod found;
mod refusal;
mod source;
mod tiff;

use found::Located;
use refusal::{damaged, Refusal, EXPORT_ADVICE};
use source::Source;
pub(crate) use tiff::CAMERA_DATA;

pub const RAW_EXTENSIONS: &[&str] = &["dng", "cr2", "cr3", "nef", "nrw", "pef", "srw"];

pub const MAX_INPUT_BYTES: u64 = 1 << 30;
pub const MAX_PREVIEW_BYTES: u64 = 128 << 20;

pub(crate) fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|extension| RAW_EXTENSIONS.contains(&extension.as_str()))
}

pub(crate) fn is_raw(path: &Path) -> bool {
    extension(path).is_some()
}

fn refuse(path: &Path, refusal: Refusal) -> ImageError {
    let path = path.display().to_string();
    match refusal {
        Refusal::Damaged(reason) => ImageError::InvalidRaw { path, reason },
        Refusal::Unsupported(reason) => ImageError::UnsupportedRaw { path, reason },
    }
}

fn locate_in<R: std::io::Read + std::io::Seek>(
    source: &mut Source<R>,
    extension: &str,
) -> Result<Located, Refusal> {
    let fallback = format!("{} file", extension.to_ascii_uppercase());
    let located = if extension == "cr3" {
        cr3::locate(source, &fallback)
    } else {
        tiff::locate(source, &fallback)
    }?;
    if located.span.length > MAX_PREVIEW_BYTES {
        return Err(refusal::unsupported(
            &located.model,
            &format!(
                "stores a preview of {} bytes, above the {} byte limit",
                located.span.length, MAX_PREVIEW_BYTES
            ),
        ));
    }
    Ok(located)
}

fn open(path: &Path) -> Result<(Source<File>, Located, String), ImageError> {
    let display = path.display().to_string();
    let read_error = |source| ImageError::Read {
        path: display.clone(),
        source,
    };
    let file = File::open(path).map_err(read_error)?;
    let length = file.metadata().map_err(read_error)?.len();
    if length > MAX_INPUT_BYTES {
        return Err(refuse(
            path,
            Refusal::Unsupported(format!(
                "it is {length} bytes, above the {MAX_INPUT_BYTES} byte limit; {EXPORT_ADVICE}"
            )),
        ));
    }
    let mut source = Source::new(file, length);
    let extension = extension(path).unwrap_or_default();
    let located = locate_in(&mut source, &extension).map_err(|refusal| refuse(path, refusal))?;
    Ok((source, located, display))
}

fn other_colour_space_without_profile(preview: &[u8], has_profile: bool) -> bool {
    if has_profile {
        return false;
    }
    let mut exif = None;
    let _ = jpeg_segments::walk(&mut Cursor::new(preview), |marker, data| {
        if marker == Marker::App(1) && data.starts_with(b"Exif\0\0") {
            exif = Some(data[6..].to_vec());
        }
        exif.is_none()
    });
    let Some(exif) = exif else {
        return false;
    };
    let length = exif.len() as u64;
    let mut source = Source::new(Cursor::new(exif), length);
    tiff::Reader::open(&mut source, 0, length)
        .and_then(|(mut reader, first)| reader.declares_other_colour_space(first))
        .unwrap_or(false)
}

pub(crate) fn holds_camera_data(exif: &[u8]) -> bool {
    let exif = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let length = exif.len() as u64;
    let mut source = Source::new(Cursor::new(exif), length);
    tiff::Reader::open(&mut source, 0, length)
        .and_then(|(mut reader, first)| reader.holds_camera_data(first))
        .unwrap_or(false)
}

fn preview_bytes(path: &Path) -> Result<(Vec<u8>, Located, String), ImageError> {
    let (mut source, located, display) = open(path)?;
    let (width, height) = located.size;
    guard::check_dimensions(&display, width, height)?;
    let preview = source
        .read(located.span.offset, located.span.length)
        .ok_or_else(|| {
            refuse(
                path,
                damaged("its preview runs past the end of the file or cannot be held in memory"),
            )
        })?;
    Ok((preview, located, display))
}

pub(crate) fn oriented_header_path(
    path: &Path,
) -> Result<(ImageHeader, image::metadata::Orientation), ImageError> {
    let (preview, located, display) = preview_bytes(path)?;
    let reader =
        ImageReader::with_format(Cursor::new(preview.as_slice()), image::ImageFormat::Jpeg);
    guard::read_header_with(
        reader,
        &display,
        |error| crate::invalid_image(&display, DecodeFormat::Jpeg, error),
        Some(located.orientation),
        false,
    )
    .map(|(header, _, orientation)| (header, orientation))
}

pub(crate) fn decode_path(path: &Path) -> Result<DecodedImage, ImageError> {
    let (preview, located, display) = preview_bytes(path)?;
    let reader =
        ImageReader::with_format(Cursor::new(preview.as_slice()), image::ImageFormat::Jpeg);
    let (image, icc, _, camera_data) = guard::decode_with(
        reader,
        &display,
        |error| crate::invalid_image(&display, DecodeFormat::Jpeg, error),
        Some(located.orientation),
        true,
    )?;
    let untagged = other_colour_space_without_profile(&preview, icc.is_some());
    Ok(DecodedImage::from_dynamic(image)
        .with_icc_profile(icc)
        .with_camera_data(camera_data || located.camera_data)
        .with_raw_preview(Some(RawPreview::new(untagged))))
}

pub(crate) fn header_path(path: &Path) -> Result<ImageHeader, ImageError> {
    summary_path(path).map(|(header, _)| header)
}

pub(crate) fn summary_path(path: &Path) -> Result<(ImageHeader, HeaderSummary), ImageError> {
    let (_, located, display) = open(path)?;
    let (width, height) = located.size;
    guard::check_dimensions(&display, width, height)?;
    let color = if located.components == 1 {
        image::ColorType::L8
    } else {
        image::ColorType::Rgb8
    };
    Ok((
        ImageHeader {
            width,
            height,
            reoriented: located.orientation != image::metadata::Orientation::NoTransforms,
        },
        HeaderSummary {
            width,
            height,
            color_type: color_type_from(color),
        },
    ))
}
