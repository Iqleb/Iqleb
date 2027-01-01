use std::borrow::Cow;

use super::bytes::Reader;
use super::error::FontError;
use super::limits::FontLimits;
use super::notes::FontNote;
use super::sfnt::{check_wrapped_flavor, read_sfnt, Font};

const MAGIC_AT: usize = 34;
const MAGIC: [u8; 2] = [0x4C, 0x50];
const VERSION_1: u32 = 0x0001_0000;
const VERSION_2_1: u32 = 0x0002_0001;
const VERSION_2_2: u32 = 0x0002_0002;
const COMPRESSED: u32 = 0x4;
const XOR: u32 = 0x1000_0000;
const XOR_KEY: u8 = 0x50;
const FIXED_FIELDS: usize = 16;
const BEFORE_NAMES: usize = 46;
const NAME_FIELDS: usize = 4;
const V1_PADDING: usize = 2;

fn known_version(version: u32) -> bool {
    matches!(version, VERSION_1 | VERSION_2_1 | VERSION_2_2)
}

pub(super) fn looks_like_eot(data: &[u8]) -> bool {
    data.get(MAGIC_AT..MAGIC_AT + 2) == Some(&MAGIC[..])
        && data.get(8..12).is_some_and(|bytes| {
            known_version(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        })
}

fn compressed_refusal() -> FontError {
    FontError::refused(
        "font-eot-compressed",
        "The file is an Embedded OpenType font compressed with MicroType Express (MTX). Iqleb does not read MTX: the compression is covered by patents whose status could not be confirmed from a primary source, and no decoder cleared for use exists. An EOT file that is not compressed converts.",
    )
}

pub fn read_eot(data: &[u8], limits: &FontLimits) -> Result<Font, FontError> {
    let mut reader = Reader::new(data);
    let size = reader.u32_le()? as usize;
    let font_size = reader.u32_le()? as usize;
    let version = reader.u32_le()?;
    let flags = reader.u32_le()?;
    if !known_version(version) {
        return Err(FontError::damaged(format!(
            "it has the unknown EOT version {version:#010x}"
        )));
    }
    if size != data.len() {
        return Err(FontError::damaged(format!(
            "its header length of {size} bytes disagrees with the file length of {} bytes",
            data.len()
        )));
    }
    reader.take(MAGIC_AT - FIXED_FIELDS)?;
    if reader.take(2)? != MAGIC {
        return Err(FontError::damaged("it is not an Embedded OpenType file"));
    }
    if flags & COMPRESSED != 0 {
        return Err(compressed_refusal());
    }
    reader.take(BEFORE_NAMES)?;
    for field in 0..NAME_FIELDS {
        if field > 0 {
            reader.take(2)?;
        }
        let length = usize::from(reader.u16_le()?);
        reader.take(length)?;
    }
    let mut lost = Vec::new();
    if version >= VERSION_2_1 {
        reader.take(2)?;
        let length = usize::from(reader.u16_le()?);
        if !reader.take(length)?.is_empty() {
            lost.push(FontNote::EotRootStringDropped);
        }
    }
    if version == VERSION_2_2 {
        reader.take(10)?;
        let length = usize::from(reader.u16_le()?);
        if !reader.take(length)?.is_empty() {
            lost.push(FontNote::EotSignatureDropped);
        }
        reader.take(4)?;
        let length = reader.u32_le()? as usize;
        if !reader.take(length)?.is_empty() {
            lost.push(FontNote::EotEudcDropped);
        }
    }
    let header_end = reader.position();
    let font_start = size
        .checked_sub(font_size)
        .filter(|start| *start >= header_end)
        .ok_or_else(|| {
            FontError::damaged(format!(
                "the font data of {font_size} bytes does not fit after the EOT header"
            ))
        })?;
    let gap = font_start - header_end;
    let padding_allowed = if version == VERSION_1 { V1_PADDING } else { 0 };
    if gap != 0
        && !(gap == padding_allowed && data[header_end..font_start].iter().all(|byte| *byte == 0))
    {
        return Err(FontError::damaged(format!(
            "the EOT header leaves {gap} unexplained bytes before the font data"
        )));
    }
    limits.check_total(font_size as u64)?;
    let payload = &data[font_start..];
    let sfnt: Cow<[u8]> = if flags & XOR != 0 {
        payload.iter().map(|byte| byte ^ XOR_KEY).collect()
    } else {
        payload.into()
    };
    check_wrapped_flavor(Reader::new(&sfnt).u32()?, "EOT")?;
    let mut font = read_sfnt(&sfnt, limits)?;
    font.wrapper.lost = lost;
    Ok(font)
}
