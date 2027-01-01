use std::collections::BTreeMap;

use flate2::Crc;

use super::{EmbeddedMedia, MediaId};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const EXIF_HEADER: &[u8] = b"Exif\0\0";
const ORIENTATION_TAG: u16 = 0x0112;
const WEBP_EXIF_FLAG: u8 = 0x08;
const WEBP_XMP_FLAG: u8 = 0x04;

pub(crate) fn remove_photo_details(media: &mut BTreeMap<MediaId, EmbeddedMedia>) {
    for picture in media.values_mut() {
        if let Some(bytes) = without_details(&picture.bytes) {
            picture.bytes = bytes;
        }
    }
}

fn without_details(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(jpeg(bytes))
    } else if bytes.starts_with(PNG_SIGNATURE) {
        Some(png(bytes))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp(bytes)
    } else {
        None
    }
}

fn jpeg(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes[..2].to_vec();
    let mut rest = &bytes[2..];
    while let Some(at) = next_marker(rest) {
        let marker = rest[at + 1];
        rest = &rest[at + 2..];
        if matches!(marker, 0x01 | 0xD0..=0xD9) {
            out.extend([0xFF, marker]);
            if marker == 0xD9 {
                break;
            }
            continue;
        }
        let Some(length) = rest.first_chunk::<2>() else {
            break;
        };
        let length = usize::from(u16::from_be_bytes(*length)).max(2);
        let segment = &rest[..length.min(rest.len())];
        rest = &rest[segment.len()..];
        let body = &segment[2..];
        if jpeg_keeps(marker, body) {
            out.extend([0xFF, marker]);
            out.extend(segment);
        } else if let Some(exif) = body.strip_prefix(EXIF_HEADER).and_then(turned) {
            out.extend([0xFF, 0xE1, 0, (2 + EXIF_HEADER.len() + exif.len()) as u8]);
            out.extend(EXIF_HEADER);
            out.extend(exif);
        }
        if marker == 0xDA {
            let end = scan_length(rest);
            out.extend(&rest[..end]);
            rest = &rest[end..];
        }
    }
    out
}

fn next_marker(rest: &[u8]) -> Option<usize> {
    rest.windows(2)
        .position(|pair| pair[0] == 0xFF && !matches!(pair[1], 0 | 0xFF))
}

fn scan_length(rest: &[u8]) -> usize {
    rest.windows(2)
        .position(|pair| pair[0] == 0xFF && !matches!(pair[1], 0 | 0xD0..=0xD7 | 0xFF))
        .unwrap_or(rest.len())
}

fn jpeg_keeps(marker: u8, body: &[u8]) -> bool {
    match marker {
        0xE0 => body.starts_with(b"JFIF\0"),
        0xE2 => body.starts_with(b"ICC_PROFILE\0"),
        0xEE => body.starts_with(b"Adobe"),
        0xE1..=0xEF | 0xFE => false,
        _ => true,
    }
}

fn png(bytes: &[u8]) -> Vec<u8> {
    let mut out = PNG_SIGNATURE.to_vec();
    let mut rest = &bytes[PNG_SIGNATURE.len()..];
    while let Some((length, after)) = rest.split_first_chunk::<4>() {
        let length = u32::from_be_bytes(*length) as usize;
        let Some((kind, after)) = after.split_first_chunk::<4>() else {
            break;
        };
        let data = &after[..length.min(after.len())];
        let size = length.saturating_add(12).min(rest.len());
        match kind {
            b"tEXt" | b"zTXt" | b"iTXt" | b"tIME" | b"caBX" => {}
            b"eXIf" => {
                if let Some(exif) = turned(data) {
                    let mut crc = Crc::new();
                    crc.update(kind);
                    crc.update(&exif);
                    out.extend((exif.len() as u32).to_be_bytes());
                    out.extend(kind);
                    out.extend(exif);
                    out.extend(crc.sum().to_be_bytes());
                }
            }
            _ => out.extend(&rest[..size]),
        }
        rest = &rest[size..];
        if kind == b"IEND" {
            break;
        }
    }
    out
}

fn webp(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes[..12].to_vec();
    let declared = u32::from_le_bytes(*bytes[4..].first_chunk()?) as usize;
    let mut rest = &bytes[12..declared.saturating_add(8).clamp(12, bytes.len())];
    let mut flags = None;
    let mut exif_kept = false;
    while let Some((kind, after)) = rest.split_first_chunk::<4>() {
        let Some((length, after)) = after.split_first_chunk::<4>() else {
            break;
        };
        let length = u32::from_le_bytes(*length) as usize;
        let data = &after[..length.min(after.len())];
        let size = length.saturating_add(8 + length % 2).min(rest.len());
        match kind {
            b"XMP " | b"C2PA" => {}
            b"EXIF" => {
                if let Some(exif) = turned(data.strip_prefix(EXIF_HEADER).unwrap_or(data)) {
                    out.extend(kind);
                    out.extend((exif.len() as u32).to_le_bytes());
                    out.extend(exif);
                    exif_kept = true;
                }
            }
            _ => {
                if kind == b"VP8X" && !data.is_empty() {
                    flags = Some(out.len() + 8);
                }
                out.extend(&rest[..size]);
            }
        }
        rest = &rest[size..];
    }
    if let Some(at) = flags {
        out[at] &= !WEBP_XMP_FLAG;
        if !exif_kept {
            out[at] &= !WEBP_EXIF_FLAG;
        }
    }
    let size = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

fn turned(exif: &[u8]) -> Option<[u8; 26]> {
    let orientation = orientation(exif).filter(|value| (2..=8).contains(value))?;
    let mut kept = *b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\0\0\0\0\0\0\0";
    kept[18..20].copy_from_slice(&orientation.to_be_bytes());
    Some(kept)
}

fn orientation(exif: &[u8]) -> Option<u16> {
    let little = exif.starts_with(b"II");
    let short = |at: usize| {
        let bytes = *exif.get(at..)?.first_chunk::<2>()?;
        Some(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let long = *exif.get(4..)?.first_chunk::<4>()?;
    let directory = if little {
        u32::from_le_bytes(long)
    } else {
        u32::from_be_bytes(long)
    } as usize;
    (0..usize::from(short(directory)?).min(exif.len() / 12))
        .map(|index| directory + 2 + index * 12)
        .find(|&entry| short(entry) == Some(ORIENTATION_TAG))
        .and_then(|entry| short(entry + 8))
}

#[cfg(test)]
mod tests;
