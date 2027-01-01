use std::io::{self, Read, Seek, SeekFrom};

use image::metadata::Orientation;

use crate::guard::{orientation_of, MAX_ANIMATION_PIXEL_COPIES};
use crate::png_profile;
use crate::raw_preview::holds_camera_data;

const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const MAX_EXIF_BYTES: u32 = 1024 * 1024;
const MAX_NON_DATA_CHUNKS: u32 = 4096;
const IMAGE_DATA_STRIDE: u64 = 64;

#[derive(Default)]
pub(crate) struct Trailing {
    pub(crate) orientation: Option<Orientation>,
    pub(crate) camera_data: bool,
}

pub(crate) fn trailing_exif<R: Read + Seek>(inner: &mut R) -> io::Result<Trailing> {
    let found = scan(inner).unwrap_or_default();
    inner.rewind()?;
    Ok(found)
}

const WINDOW_BYTES: usize = 64 * 1024;

struct Window {
    start: u64,
    bytes: Vec<u8>,
}

fn read_at<R: Read + Seek>(
    inner: &mut R,
    window: &mut Window,
    at: u64,
    buf: &mut [u8],
) -> io::Result<()> {
    if buf.len() > WINDOW_BYTES {
        inner.seek(SeekFrom::Start(at))?;
        return inner.read_exact(buf);
    }
    let end = at + buf.len() as u64;
    if at < window.start || end > window.start + window.bytes.len() as u64 {
        inner.seek(SeekFrom::Start(at))?;
        window.bytes.resize(WINDOW_BYTES, 0);
        let mut filled = 0;
        while filled < WINDOW_BYTES {
            match inner.read(&mut window.bytes[filled..])? {
                0 => break,
                n => filled += n,
            }
        }
        window.bytes.truncate(filled);
        window.start = at;
        if (filled as u64) < buf.len() as u64 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    let offset = (at - window.start) as usize;
    buf.copy_from_slice(&window.bytes[offset..offset + buf.len()]);
    Ok(())
}

fn scan<R: Read + Seek>(inner: &mut R) -> io::Result<Trailing> {
    let total = inner.seek(SeekFrom::End(0))?;
    let mut window = Window {
        start: 0,
        bytes: Vec::new(),
    };
    let mut signature = [0u8; 8];
    read_at(inner, &mut window, 0, &mut signature)?;
    let mut found = Trailing::default();
    if signature != SIGNATURE {
        return Ok(found);
    }
    let mut at = 8u64;
    let mut after_data = false;
    let mut non_data_chunks = 0u32;
    let mut pixels = 1u64;
    let mut animated = false;
    let mut frame_controls = 0u64;
    let mut profile_seen = false;
    while at + 12 <= total {
        let mut head = [0u8; 8];
        read_at(inner, &mut window, at, &mut head)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let end = at + 12 + u64::from(length);
        let kind = &head[4..];
        if end > total || kind == b"IEND" {
            break;
        }
        if kind == b"IDAT" {
            after_data = true;
            let ahead = at + IMAGE_DATA_STRIDE * (u64::from(length) + 12);
            let mut probe = [0u8; 8];
            let same_again =
                ahead + 12 <= total && read_at(inner, &mut window, ahead, &mut probe).is_ok();
            at = if same_again && probe == head {
                ahead
            } else {
                end
            };
            continue;
        }
        if animated && (*kind == *b"fdAT" && length > 4 || *kind == *b"fcTL" && frame_controls > 0)
        {
            frame_controls -= u64::from(*kind == *b"fcTL");
            at = end;
            continue;
        }
        if kind == b"IHDR" && length >= 8 {
            let mut size = [0u8; 8];
            read_at(inner, &mut window, at + 8, &mut size)?;
            let side = |i: usize| u64::from(u32::from_be_bytes(size[i..i + 4].try_into().unwrap()));
            pixels = (side(0) * side(4)).max(1);
        }
        if kind == b"acTL" && length >= 4 && !animated {
            let mut declared = [0u8; 4];
            read_at(inner, &mut window, at + 8, &mut declared)?;
            let frames = u64::from(u32::from_be_bytes(declared));
            animated = true;
            frame_controls = frames.min(MAX_ANIMATION_PIXEL_COPIES / pixels);
        }
        non_data_chunks += 1;
        if non_data_chunks > MAX_NON_DATA_CHUNKS {
            break;
        }
        if kind == b"eXIf" && length <= MAX_EXIF_BYTES {
            let mut body = vec![0u8; length.min(MAX_EXIF_BYTES) as usize + 4];
            read_at(inner, &mut window, at + 8, &mut body)?;
            let (payload, crc) = body.split_at(length as usize);
            let checksum = crc32(&[b"eXIf".as_slice(), payload].concat());
            if crc == checksum.to_be_bytes() {
                found.camera_data |= holds_camera_data(payload);
                if let Some(orientation) = orientation_of(payload) {
                    found.orientation = after_data.then_some(orientation);
                    return Ok(found);
                }
            }
        }
        if !profile_seen
            && matches!(kind, b"tEXt" | b"zTXt" | b"iTXt")
            && length as usize >= png_profile::KEYWORD_BYTES
        {
            if let Some(payload) = raw_profile(inner, &mut window, at, length, kind)? {
                profile_seen = true;
                found.camera_data |= holds_camera_data(&payload);
                found.orientation = orientation_of(&payload);
            }
        }
        at = end;
    }
    Ok(found)
}

fn raw_profile<R: Read + Seek>(
    inner: &mut R,
    window: &mut Window,
    at: u64,
    length: u32,
    kind: &[u8],
) -> io::Result<Option<Vec<u8>>> {
    let mut keyword = [0u8; png_profile::KEYWORD_BYTES];
    read_at(inner, window, at + 8, &mut keyword)?;
    if !png_profile::has_keyword(&keyword) {
        return Ok(None);
    }
    if length > MAX_EXIF_BYTES {
        return Ok(Some(Vec::new()));
    }
    let mut body = vec![0u8; length.min(MAX_EXIF_BYTES) as usize + 4];
    read_at(inner, window, at + 8, &mut body)?;
    let (data, crc) = body.split_at(length as usize);
    let checksum = crc32(&[kind, data].concat());
    Ok(Some(
        (crc == checksum.to_be_bytes())
            .then(|| png_profile::payload(kind, data))
            .flatten()
            .unwrap_or_default(),
    ))
}

pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests;
