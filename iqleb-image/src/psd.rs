use std::fs::File;
use std::io::{BufReader, Seek, SeekFrom};
use std::path::Path;

use crate::decode::{color_type_from, HeaderSummary};
use crate::guard::{self, Decoding, ImageHeader};
use crate::{DecodedImage, ImageError};

mod pixels;
mod sections;

use sections::{Layout, Mode};

pub(crate) fn is_psd(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("psd") || extension.eq_ignore_ascii_case("psb")
        })
}

fn invalid(source: &str, reason: impl Into<String>) -> ImageError {
    ImageError::InvalidPsd {
        path: source.to_string(),
        reason: reason.into(),
    }
}

fn unsupported(source: &str, reason: impl Into<String>) -> ImageError {
    ImageError::UnsupportedPsd {
        path: source.to_string(),
        reason: reason.into(),
    }
}

fn open(path: &Path) -> Result<(BufReader<File>, u64, String), ImageError> {
    let display = path.display().to_string();
    let read_error = |source| ImageError::Read {
        path: display.clone(),
        source,
    };
    let file = File::open(path).map_err(read_error)?;
    let length = file.metadata().map_err(read_error)?.len();
    Ok((BufReader::new(file), length, display))
}

fn checked(path: &Path) -> Result<(BufReader<File>, Layout, String), ImageError> {
    let (mut reader, length, display) = open(path)?;
    let layout = sections::read(&mut reader, length, &display)?;
    let header = &layout.header;
    let per_pixel = u64::from(layout.needed_channels()) * header.sample_bytes()
        + u64::from(layout.color().channel_count()) * 3;
    guard::check_in_house_decode(
        &display,
        "PSD",
        Decoding::Psd,
        header.width,
        header.height,
        per_pixel,
    )?;
    Ok((reader, layout, display))
}

pub(crate) fn decode_path(path: &Path) -> Result<DecodedImage, ImageError> {
    let (mut reader, layout, display) = checked(path)?;
    reader
        .seek(SeekFrom::Start(layout.data_start))
        .map_err(|source| ImageError::Read {
            path: display.clone(),
            source,
        })?;
    let planes = pixels::read_planes(&mut reader, &layout).map_err(|reason| match reason {
        pixels::Failure::Damaged(reason) => invalid(&display, reason),
        pixels::Failure::Unreadable(reason) => ImageError::InvalidPsdRead {
            path: display.clone(),
            reason,
        },
        pixels::Failure::Unsupported(reason) => unsupported(&display, reason),
    })?;
    let image = pixels::compose(&layout, planes);
    let converted = layout.header.mode == Mode::Cmyk;
    Ok(DecodedImage::from_dynamic(image)
        .with_camera_data(layout.camera_data)
        .with_icc_profile(if converted { None } else { layout.icc })
        .with_converted_from(converted.then_some("CMYK")))
}

pub(crate) fn header_path(path: &Path) -> Result<ImageHeader, ImageError> {
    summary_path(path).map(|(header, _)| header)
}

pub(crate) fn summary_path(path: &Path) -> Result<(ImageHeader, HeaderSummary), ImageError> {
    let (_, layout, _) = checked(path)?;
    let (width, height) = (layout.header.width, layout.header.height);
    Ok((
        ImageHeader {
            width,
            height,
            reoriented: false,
        },
        HeaderSummary {
            width,
            height,
            color_type: color_type_from(layout.color()),
        },
    ))
}
