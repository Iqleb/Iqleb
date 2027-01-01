use std::io;
use std::path::Path;

use image::error::{
    DecodingError, LimitError, LimitErrorKind, UnsupportedError, UnsupportedErrorKind,
};
use image::ImageFormat;
use tiff::TiffError;

use crate::guard;
use crate::ImageError;

fn unsupported_page(
    path: &str,
    page: usize,
    colour: Option<tiff::ColorType>,
    error: UnsupportedError,
) -> ImageError {
    ImageError::UnsupportedTiffPage {
        path: path.to_string(),
        page,
        variant: match (error.kind(), colour) {
            (UnsupportedErrorKind::GenericFeature(feature), _) => feature,
            (UnsupportedErrorKind::Color(_), Some(colour)) => {
                format!("colour type {colour:?} is unsupported")
            }
            _ => error.to_string(),
        },
    }
}

pub(super) fn page_error(
    path: &Path,
    page: usize,
    colour: Option<tiff::ColorType>,
) -> impl Fn(image::ImageError) -> ImageError + '_ {
    move |source| {
        if let image::ImageError::Unsupported(error) = source {
            unsupported_page(&path.display().to_string(), page, colour, error)
        } else {
            map_image_error(&path.display().to_string(), source)
        }
    }
}

pub(crate) fn memory_error(
    source_name: &str,
    format: &'static str,
    colour: Option<tiff::ColorType>,
    source: image::ImageError,
) -> ImageError {
    if let image::ImageError::Unsupported(error) = source {
        unsupported_page(source_name, 1, colour, error)
    } else {
        let invalid = |source| ImageError::InvalidImageData { format, source };
        guard::limit_rejection(source, source_name, &invalid)
    }
}

pub(super) fn tiff_error(path: &Path, page: usize) -> impl Fn(TiffError) -> ImageError + '_ {
    move |error| match error {
        TiffError::FormatError(tiff::TiffFormatError::StripTileTagConflict) => {
            ImageError::UnsupportedTiffPage {
                path: path.display().to_string(),
                page,
                variant: "its strip or tile byte counts are missing".to_string(),
            }
        }
        error => page_error(path, page, None)(image_error(error)),
    }
}

pub(super) fn invalid_tiff(path: &str, source: image::ImageError) -> ImageError {
    crate::invalid_image(path, crate::DecodeFormat::Tiff, source)
}

pub(super) fn map_image_error(path: &str, source: image::ImageError) -> ImageError {
    let invalid = |source| invalid_tiff(path, source);
    guard::limit_rejection(source, path, &invalid)
}

fn image_error(error: TiffError) -> image::ImageError {
    match error {
        TiffError::IoError(error) => image::ImageError::IoError(error),
        error
        @ (TiffError::FormatError(_) | TiffError::IntSizeError | TiffError::UsageError(_)) => {
            image::ImageError::Decoding(DecodingError::new(ImageFormat::Tiff.into(), error))
        }
        TiffError::UnsupportedError(error) => {
            image::ImageError::Unsupported(UnsupportedError::from_format_and_kind(
                ImageFormat::Tiff.into(),
                UnsupportedErrorKind::GenericFeature(error.to_string()),
            ))
        }
        TiffError::LimitsExceeded => {
            image::ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory))
        }
    }
}

pub(super) fn invalid_header(
    message: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> image::ImageError {
    image::ImageError::Decoding(DecodingError::new(
        ImageFormat::Tiff.into(),
        io::Error::new(io::ErrorKind::InvalidData, message),
    ))
}
