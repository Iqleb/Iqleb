use std::io::{Read, Seek};
use std::path::Path;

use image::codecs::webp::WebPDecoder;
use image::{ImageDecoder, ImageFormat};

use super::gif_decoder::GifDecoder;
use super::stream::guarded;
use super::{open, webp, Opened};
use crate::{DecodeFormat, ImageError};

pub(super) fn declared_count(path: &Path) -> Result<usize, ImageError> {
    match DecodeFormat::from_path(path)? {
        DecodeFormat::Gif => count_gif(path),
        DecodeFormat::Webp => Ok(count_webp(path)?.unwrap_or(1)),
        _ => apng_frames_in(open(path)?),
    }
}

pub(super) fn apng_frames_in((display, mut reader): Opened) -> Result<usize, ImageError> {
    let unreadable = |source| ImageError::Read {
        path: display.clone(),
        source,
    };
    reader.seek_relative(8).map_err(unreadable)?;
    loop {
        let mut header = [0u8; 8];
        reader.read_exact(&mut header).map_err(unreadable)?;
        let length = i64::from(u32::from_be_bytes([
            header[0], header[1], header[2], header[3],
        ]));
        match &header[4..] {
            b"acTL" => {
                let mut frames = [0u8; 4];
                reader.read_exact(&mut frames).map_err(unreadable)?;
                return Ok(u32::from_be_bytes(frames) as usize);
            }
            b"IDAT" => return Ok(1),
            _ => reader.seek_relative(length + 4).map_err(unreadable)?,
        }
    }
}

pub(super) fn count_gif(path: &Path) -> Result<usize, ImageError> {
    count_gif_frames(path, true)
}

pub(super) fn count_gif_frames(path: &Path, guard_memory: bool) -> Result<usize, ImageError> {
    let (display, mut reader) = open(path)?;
    let invalid =
        |source: image::ImageError| crate::invalid_image(&display, DecodeFormat::Gif, source);
    let mut decoder = GifDecoder::new(&mut reader).map_err(&invalid)?;
    if guard_memory {
        let extra = decoder.composition_bytes();
        guarded(&mut decoder, &display, ImageFormat::Gif, extra, &invalid)?;
    }
    drop(decoder);
    reader.rewind().map_err(|source| ImageError::Read {
        path: display.clone(),
        source,
    })?;
    let mut options = gif::DecodeOptions::new();
    options.skip_frame_decoding(true);
    let mut walker = options
        .read_info(reader)
        .map_err(|e| invalid(gif_error(e)))?;
    let mut count = 0usize;
    loop {
        match walker.next_frame_info() {
            Ok(Some(_)) => count += 1,
            Ok(None) => break,
            Err(e) => return Err(invalid(gif_error(e))),
        }
    }
    Ok(count)
}

pub(super) fn gif_error(error: gif::DecodingError) -> image::ImageError {
    match error {
        gif::DecodingError::Io(source) => image::ImageError::IoError(source),
        other => image::ImageError::Decoding(image::error::DecodingError::new(
            ImageFormat::Gif.into(),
            other,
        )),
    }
}

pub(super) fn count_webp(path: &Path) -> Result<Option<usize>, ImageError> {
    count_webp_frames(path, true)
}

pub(super) fn count_webp_frames(
    path: &Path,
    guard_memory: bool,
) -> Result<Option<usize>, ImageError> {
    count_webp_in(open(path)?, guard_memory)
}

pub(super) fn count_webp_in(
    (display, mut reader): Opened,
    guard_memory: bool,
) -> Result<Option<usize>, ImageError> {
    let invalid =
        |source: image::ImageError| crate::invalid_image(&display, DecodeFormat::Webp, source);
    let extra = crate::guard::animated_webp_extra_bytes(&mut reader, &display)?;
    let mut decoder = WebPDecoder::new(&mut reader).map_err(&invalid)?;
    if !decoder.has_animation() {
        return Ok(None);
    }
    if guard_memory {
        guarded(&mut decoder, &display, ImageFormat::WebP, extra, &invalid)?;
    }
    let (width, height) = decoder.dimensions();
    crate::integrity::check_webp(&mut reader).map_err(&invalid)?;
    webp::count_anmf(reader, width, height)
        .map(Some)
        .map_err(invalid)
}
