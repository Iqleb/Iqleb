use std::path::Path;

use image::ImageFormat;

use crate::decode::HeaderSummary;
use crate::guard::{self, Decoding, ImageHeader};
use crate::{DecodeFormat, DecodedImage, EncodeFormat, FrameLayout, ImageError};

mod dib;
mod legacy;
mod read;

use read::{Entry, Kind, Opened};

pub const MAX_ICON_ENTRIES: usize = 1024;
pub const MAX_ICON_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ICON_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const ICO_MAX_SIDE: u32 = 256;
pub const ICNS_SIDES: [u32; 7] = [16, 32, 64, 128, 256, 512, 1024];

pub(crate) const PNG_SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

pub(crate) const ICNS_PNG_TYPES: [([u8; 4], u32); 11] = [
    (*b"icp4", 16),
    (*b"icp5", 32),
    (*b"icp6", 64),
    (*b"ic07", 128),
    (*b"ic08", 256),
    (*b"ic09", 512),
    (*b"ic10", 1024),
    (*b"ic11", 32),
    (*b"ic12", 64),
    (*b"ic13", 256),
    (*b"ic14", 512),
];

pub(crate) fn allowed_sizes(format: EncodeFormat) -> String {
    match format {
        EncodeFormat::Ico => format!("1 to {ICO_MAX_SIDE} px wide and 1 to {ICO_MAX_SIDE} px tall"),
        _ => {
            let sizes: Vec<String> = ICNS_SIDES
                .iter()
                .map(|side| format!("{side}×{side}"))
                .collect();
            match sizes.split_last() {
                Some((last, head)) => format!("{} and {last} px", head.join(", ")),
                None => String::new(),
            }
        }
    }
}

pub(crate) fn check_size(format: EncodeFormat, width: u32, height: u32) -> Result<(), ImageError> {
    let allowed = match format {
        EncodeFormat::Ico => {
            (1..=ICO_MAX_SIDE).contains(&width) && (1..=ICO_MAX_SIDE).contains(&height)
        }
        EncodeFormat::Icns => width == height && ICNS_SIDES.contains(&width),
        _ => return Ok(()),
    };
    if allowed {
        return Ok(());
    }
    Err(ImageError::IconSizeNotAllowed {
        format: format.label(),
        width,
        height,
        allowed: allowed_sizes(format),
    })
}

fn out_of_range(path: &Path, index: usize, count: usize) -> ImageError {
    ImageError::FrameOutOfRange {
        path: path.display().to_string(),
        index,
        count,
    }
}

fn checked_header(source: &str, width: u32, height: u32) -> Result<ImageHeader, ImageError> {
    guard::check_in_house_decode(
        source,
        "icon",
        Decoding::Still(Some(ImageFormat::Png)),
        width,
        height,
        4,
    )?;
    Ok(ImageHeader {
        width,
        height,
        reoriented: false,
    })
}

pub(crate) fn frame_count(path: &Path, format: DecodeFormat) -> Result<usize, ImageError> {
    Opened::open(path, format)?
        .entries()
        .map(|entries| entries.len())
}

pub(crate) fn layouts(path: &Path, format: DecodeFormat) -> Result<Vec<FrameLayout>, ImageError> {
    let mut opened = Opened::open(path, format)?;
    let mut layouts = Vec::new();
    for entry in opened.entries()? {
        let (width, height) = opened.dimensions(&entry)?;
        layouts.push(FrameLayout {
            width,
            height,
            channels: 4,
            sample_bytes: 1,
            frames: 1,
        });
    }
    Ok(layouts)
}

pub(crate) fn header(path: &Path, format: DecodeFormat) -> Result<ImageHeader, ImageError> {
    let mut opened = Opened::open(path, format)?;
    let entries = opened.entries()?;
    let (width, height) = opened.dimensions(&entries[0])?;
    checked_header(&path.display().to_string(), width, height)
}

pub(crate) fn frame_size(
    path: &Path,
    format: DecodeFormat,
    index: usize,
) -> Result<(u32, u32), ImageError> {
    let mut opened = Opened::open(path, format)?;
    let entries = opened.entries()?;
    let entry = entries
        .get(index)
        .ok_or_else(|| out_of_range(path, index, entries.len()))?;
    opened.dimensions(entry)
}

pub(crate) fn decode_frame(
    path: &Path,
    format: DecodeFormat,
    index: usize,
) -> Result<DecodedImage, ImageError> {
    let mut opened = Opened::open(path, format)?;
    let entries = opened.entries()?;
    let entry = entries
        .get(index)
        .ok_or_else(|| out_of_range(path, index, entries.len()))?;
    decode_entry(&mut opened, entry)
}

pub(crate) fn decode_frames(
    path: &Path,
    format: DecodeFormat,
    mut each: impl FnMut(Result<DecodedImage, ImageError>) -> bool,
) -> Result<(), ImageError> {
    let mut opened = Opened::open(path, format)?;
    for entry in opened.entries()? {
        if !each(decode_entry(&mut opened, &entry)) {
            break;
        }
    }
    Ok(())
}

pub(crate) fn matches_signature(bytes: &[u8]) -> Option<DecodeFormat> {
    DecodeFormat::from_signature(bytes).filter(|format| format.is_icon())
}

pub(crate) fn decode_memory(
    bytes: &[u8],
    format: DecodeFormat,
) -> Result<DecodedImage, ImageError> {
    let mut opened = Opened::memory(bytes, format)?;
    let entries = opened.entries()?;
    decode_entry(&mut opened, &entries[0])
}

pub(crate) fn header_memory(bytes: &[u8], format: DecodeFormat) -> Result<ImageHeader, ImageError> {
    let mut opened = Opened::memory(bytes, format)?;
    let entries = opened.entries()?;
    let (width, height) = opened.dimensions(&entries[0])?;
    checked_header("<input>", width, height)
}

pub(crate) fn summary(
    path: &Path,
    format: DecodeFormat,
    frame: Option<usize>,
) -> Result<HeaderSummary, ImageError> {
    let image = decode_frame(path, format, frame.unwrap_or(0))?;
    Ok(HeaderSummary {
        width: image.width(),
        height: image.height(),
        color_type: image.color_type(),
    })
}

fn decode_entry(opened: &mut Opened<'_>, entry: &Entry) -> Result<DecodedImage, ImageError> {
    match entry.kind {
        Kind::Unsupported(what) => Err(opened.damaged(format!(
            "the {} image uses {what}, which Iqleb doesn't read",
            entry.label()
        ))),
        Kind::Legacy { mask, skip } => {
            let data = opened.bytes(entry.offset, entry.len)?;
            let alpha = mask
                .map(|(offset, len)| opened.bytes(offset, len))
                .transpose()?;
            legacy::decode(opened, &data, alpha.as_deref(), entry.side, skip)
        }
        Kind::Embedded => {
            let bytes = opened.bytes(entry.offset, entry.len)?;
            if bytes.starts_with(&PNG_SIGNATURE) {
                opened.decode_png(&bytes)
            } else if opened.format == DecodeFormat::Ico {
                dib::decode(opened, &bytes)
            } else {
                Err(opened.damaged(format!(
                    "the {} image is JPEG 2000 or another encoding Iqleb doesn't read",
                    entry.label()
                )))
            }
        }
    }
}
