//! Multi-frame image support.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::atomic::Ordering;

use image::{DynamicImage, Frame};

use crate::gif_extensions::Lenient;
use crate::guard;
use crate::{DecodeFormat, DecodedImage, ImageError, ImageMemoryDetail};

mod apng;
mod count;
pub(crate) mod gif_decoder;
mod stream;
pub(crate) mod webp;

use count::{count_gif, count_gif_frames, count_webp, count_webp_frames, declared_count};
use stream::{with_frames, with_frames_reaching, Tags};

pub fn frame_count(path: &Path) -> Result<usize, ImageError> {
    if crate::svg::is_svg(path) {
        return Ok(1);
    }
    if crate::psd::is_psd(path) || crate::raw_preview::is_raw(path) {
        return crate::read_header_from_path(path).map(|_| 1);
    }
    if DecodeFormat::from_path(path)? == DecodeFormat::Tiff {
        return crate::tiff_pages::page_count(path);
    }
    if let Some(format) = icon_format(path) {
        return crate::icon::frame_count(path, format);
    }
    let counted = match DecodeFormat::from_path(path)? {
        DecodeFormat::Gif => Some(count_gif(path)?),
        DecodeFormat::Webp => count_webp(path)?,
        _ => with_frames(path, |frames, _| {
            let mut count = 0usize;
            for frame in frames {
                frame?;
                count += 1;
            }
            Ok(count)
        })?,
    };
    match counted {
        Some(count) => Ok(count),
        None => {
            crate::read_header_from_path(path)?;
            Ok(1)
        }
    }
}

pub(crate) fn count_as(path: &Path, format: DecodeFormat) -> Result<usize, ImageError> {
    let counted = match format {
        DecodeFormat::Tiff => crate::tiff_pages::page_count(path)?,
        DecodeFormat::Webp => {
            count::count_webp_in(open_as(path, Some(format))?, true)?.unwrap_or(1)
        }
        DecodeFormat::Png => count::apng_frames_in(open_as(path, Some(format))?)?,
        _ => 1,
    };
    Ok(counted.max(1))
}

pub fn frame_count_from_headers(path: &Path) -> Result<usize, ImageError> {
    let png = !crate::svg::is_svg(path)
        && !crate::psd::is_psd(path)
        && !crate::raw_preview::is_raw(path)
        && DecodeFormat::from_path(path)? == DecodeFormat::Png;
    if !png {
        return frame_count(path);
    }
    crate::read_header_from_path(path)?;
    declared_count(path).map(|count| count.max(1))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameLayout {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub sample_bytes: u8,
    pub frames: u64,
}

pub fn frame_layouts(path: &Path) -> Result<Vec<FrameLayout>, ImageError> {
    if matches!(DecodeFormat::from_path(path), Ok(DecodeFormat::Tiff))
        && !crate::raw_preview::is_raw(path)
    {
        return crate::tiff_pages::page_layouts(path);
    }
    if let Some(format) = icon_format(path) {
        return crate::icon::layouts(path, format);
    }
    let count = frame_count(path)?;
    let header = crate::read_header_from_path(path)?;
    if count > 1 {
        let source = path.display().to_string();
        guard::check_animation_reach(&source, count - 1, header.width, header.height)?;
    }
    let layout = FrameLayout {
        width: header.width,
        height: header.height,
        channels: 4,
        sample_bytes: 1,
        frames: count as u64,
    };
    Ok(vec![layout])
}

pub fn frame_count_for_inspection(path: &Path) -> Result<usize, ImageError> {
    if crate::svg::is_svg(path) || crate::psd::is_psd(path) || crate::raw_preview::is_raw(path) {
        return Ok(1);
    }
    let format = DecodeFormat::from_path(path)?;
    if format == DecodeFormat::Gif {
        return count_gif_frames(path, false);
    }
    match frame_count(path) {
        Err(ImageError::NeedsMemory {
            detail: ImageMemoryDetail::DecoderLimits { .. },
            ..
        }) if format != DecodeFormat::Tiff => match format {
            DecodeFormat::Webp => Ok(count_webp_frames(path, false)?.unwrap_or(1)),
            DecodeFormat::Png => declared_count(path),
            _ => Ok(1),
        },
        counted => counted,
    }
}

pub fn frame_decode_concurrency(path: &Path) -> usize {
    if matches!(
        DecodeFormat::from_path(path),
        Ok(DecodeFormat::Tiff | DecodeFormat::Gif)
    ) {
        return crate::read_header_from_path(path).map_or(usize::MAX, |header| {
            guard::budgeted_frame_concurrency(header.width, header.height)
        });
    }
    if matches!(DecodeFormat::from_path(path), Ok(DecodeFormat::Png)) {
        return apng_canvas(path).map_or(usize::MAX, |(width, height, color)| {
            guard::apng_concurrency(width, height, color)
        });
    }
    if !matches!(DecodeFormat::from_path(path), Ok(DecodeFormat::Webp)) {
        return usize::MAX;
    }
    open(path)
        .ok()
        .and_then(|(_, reader)| webp::animated_canvas(reader))
        .map_or(usize::MAX, guard::animated_webp_concurrency)
}

fn apng_canvas(path: &Path) -> Option<(u32, u32, image::ColorType)> {
    let (_, reader) = open(path).ok()?;
    let decoder = crate::png_decoder::PngDecoder::new(reader).ok()?;
    let (width, height) = image::ImageDecoder::dimensions(&decoder);
    decoder
        .is_apng()
        .then(|| (width, height, image::ImageDecoder::color_type(&decoder)))
}

pub fn decode_frame(path: &Path, index: usize) -> Result<DecodedImage, ImageError> {
    crate::guard::forget_decode_charge();
    if crate::svg::is_svg(path) || crate::psd::is_psd(path) || crate::raw_preview::is_raw(path) {
        return crate::decode_for_inspection(path, Some(index));
    }
    if DecodeFormat::from_path(path)? == DecodeFormat::Tiff {
        return crate::tiff_pages::decode_page(path, index);
    }
    if let Some(format) = icon_format(path) {
        return crate::icon::decode_frame(path, format, index);
    }
    let found = with_frames_reaching(path, index.saturating_add(1), |frames, tags| {
        let mut seen = 0usize;
        for frame in frames {
            let frame = frame?;
            if seen == index {
                return Ok((Some(tagged(frame, tags)), seen + 1));
            }
            seen += 1;
        }
        Ok((None, seen))
    });
    let found = match found {
        Err(refusal @ ImageError::NeedsMemory { .. }) => {
            let count = declared_count(path)?;
            if index >= count {
                Ok(Some((None, count)))
            } else {
                Err(refusal)
            }
        }
        found => found,
    }?;

    match found {
        Some((Some(image), _)) => Ok(image),
        Some((None, count)) => Err(out_of_range(path, index, count)),
        None if index == 0 => crate::decode_from_path(path),
        None => Err(out_of_range(path, index, 1)),
    }
}

pub fn decode_frames(
    path: &Path,
    mut each: impl FnMut(Result<DecodedImage, ImageError>) -> bool,
) -> Result<(), ImageError> {
    crate::guard::forget_decode_charge();
    if crate::svg::is_svg(path) || crate::psd::is_psd(path) || crate::raw_preview::is_raw(path) {
        each(crate::decode_from_path(path));
        return Ok(());
    }
    if DecodeFormat::from_path(path)? == DecodeFormat::Tiff {
        return crate::tiff_pages::decode_pages(path, each);
    }
    if let Some(format) = icon_format(path) {
        return crate::icon::decode_frames(path, format, each);
    }
    let limit = if DecodeFormat::from_path(path)? == DecodeFormat::Gif {
        count_gif(path)?
    } else {
        usize::MAX
    };
    with_frames(path, |frames, tags| {
        for frame in frames.take(limit) {
            if !each(Ok(tagged(frame?, tags.clone()))) {
                break;
            }
        }
        Ok(())
    })?;
    Ok(())
}

fn icon_format(path: &Path) -> Option<DecodeFormat> {
    DecodeFormat::from_path(path)
        .ok()
        .filter(|format| format.is_icon())
}

fn tagged(
    frame: Frame,
    (icc, reduced_from, resolution, strays, camera_data): Tags,
) -> DecodedImage {
    let skipped = strays.map_or(0, |count| count.load(Ordering::Relaxed));
    DecodedImage::from_dynamic(DynamicImage::ImageRgba8(frame.into_buffer()))
        .with_skipped_gif_bytes(skipped)
        .with_camera_data(camera_data)
        .with_icc_profile(icc)
        .with_reduced_from(reduced_from)
        .with_resolution(resolution)
}

fn out_of_range(path: &Path, index: usize, count: usize) -> ImageError {
    ImageError::FrameOutOfRange {
        path: path.display().to_string(),
        index,
        count,
    }
}

type Opened = (String, BufReader<Lenient<File>>);

fn open(path: &Path) -> Result<Opened, ImageError> {
    open_as(path, None)
}

fn open_as(path: &Path, format: Option<DecodeFormat>) -> Result<Opened, ImageError> {
    let display = path.display().to_string();
    let file = File::open(path).map_err(|source| ImageError::Read {
        path: display.clone(),
        source,
    })?;
    let format = format
        .map_or_else(|| DecodeFormat::from_path(path), Ok)?
        .image_format()
        .ok_or_else(|| crate::unsupported_input(path))?;
    Ok((display, BufReader::new(Lenient::new(file, format))))
}

#[cfg(test)]
#[path = "../tests/support/animation_fixtures.rs"]
pub(crate) mod fixture;

#[cfg(test)]
mod tests;
