use std::io::{self, BufRead, Read, Seek, SeekFrom};

use image::error::{DecodingError, ImageFormatHint};
use image::{ImageError, ImageFormat, ImageResult};

pub(crate) fn check_jpeg(mut jpeg: impl BufRead + Seek) -> ImageResult<()> {
    let missing_end = || truncated(ImageFormat::Jpeg, "missing end-of-image marker".to_string());
    if byte(&mut jpeg)? != Some(0xff) || byte(&mut jpeg)? != Some(0xd8) {
        return Ok(());
    }
    loop {
        match next_marker(&mut jpeg)? {
            None => return Err(missing_end()),
            Some(0xd9) => return Ok(()),
            Some(0xd8 | 0x01) => {}
            Some(_) => {
                let (Some(high), Some(low)) = (byte(&mut jpeg)?, byte(&mut jpeg)?) else {
                    return Err(missing_end());
                };
                let skip = u16::from_be_bytes([high, low]).saturating_sub(2);
                jpeg.seek_relative(i64::from(skip))?;
            }
        }
    }
}

pub(crate) fn check_webp(mut webp: impl Read + Seek) -> ImageResult<()> {
    let mut head = [0; 30];
    webp.rewind()?;
    if webp.read_exact(&mut head).is_err()
        || head[..4] != *b"RIFF"
        || head[12..16] != *b"VP8X"
        || head[20] & 2 == 0
    {
        return Ok(());
    }
    let declared = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]])) + 8;
    let length = webp.seek(SeekFrom::End(0))?;
    if length < declared {
        return Err(truncated(
            ImageFormat::WebP,
            format!("shorter than its RIFF size ({length} of {declared} bytes)"),
        ));
    }
    Ok(())
}

pub(crate) fn webp_cut_short(path: &str, head: &[u8], source: &ImageError) -> bool {
    let (ImageError::Decoding(error), [b'R', b'I', b'F', b'F', size @ .., b'W', b'E', b'B', b'P']) =
        (source, head.get(..12).unwrap_or_default())
    else {
        return false;
    };
    let declared = u64::from(u32::from_le_bytes(size.try_into().unwrap())) + 8;
    !error.to_string().contains("file is truncated")
        && std::fs::metadata(path).is_ok_and(|file| file.len() < declared)
}

fn next_marker(jpeg: &mut impl BufRead) -> io::Result<Option<u8>> {
    loop {
        let buffered = jpeg.fill_buf()?;
        if buffered.is_empty() {
            return Ok(None);
        }
        let at = buffered.iter().position(|&b| b == 0xff);
        let consumed = at.map_or(buffered.len(), |at| at + 1);
        jpeg.consume(consumed);
        if at.is_none() {
            continue;
        }
        loop {
            match byte(jpeg)? {
                None => return Ok(None),
                Some(0xff) => {}
                Some(0x00 | 0xd0..=0xd7) => break,
                Some(marker) => return Ok(Some(marker)),
            }
        }
    }
}

fn byte(reader: &mut impl BufRead) -> io::Result<Option<u8>> {
    let next = reader.fill_buf()?.first().copied();
    if next.is_some() {
        reader.consume(1);
    }
    Ok(next)
}

fn truncated(format: ImageFormat, detail: String) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Exact(format),
        format!("file is truncated: {detail}"),
    ))
}

#[cfg(test)]
mod tests;
