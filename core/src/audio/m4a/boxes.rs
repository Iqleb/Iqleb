use std::io::{Read, Seek, SeekFrom};

use super::super::bytes::{damaged, Bytes, MAX_CHUNKS};
use super::super::error::CodecError;

pub(super) use crate::iso_bmff::FourCc;
use crate::iso_bmff::{Fault, Siblings};

#[derive(Debug, Clone, Copy)]
pub(super) struct BoxAt {
    pub kind: FourCc,
    pub body: u64,
    pub end: u64,
}

pub(super) fn top_level<R: Read + Seek>(file: &mut R, len: u64) -> Result<Vec<BoxAt>, CodecError> {
    let mut boxes = Vec::new();
    let mut at = 0;
    while at < len {
        if boxes.len() >= MAX_CHUNKS {
            return Err(damaged("the file holds too many top-level boxes"));
        }
        if len - at < 8 {
            return Err(damaged("the file ends inside a box header"));
        }
        file.seek(SeekFrom::Start(at))?;
        let mut header = [0; 16];
        let read = file.read(&mut header)?;
        let mut fields = Bytes::new(&header[..read]);
        let size = u64::from(fields.u32_be()?);
        let kind = fields.array()?;
        let (body, end) = match size {
            0 => (at + 8, len),
            1 => {
                let size = fields.u64_be()?;
                (
                    at + 16,
                    at.checked_add(size)
                        .filter(|end| size >= 16 && *end >= at + 16)
                        .ok_or_else(|| damaged("a box declares an impossible size"))?,
                )
            }
            2..=7 => return Err(damaged("a box declares an impossible size")),
            size => (at + 8, at + size),
        };
        if end > len {
            return Err(damaged(format!(
                "the '{}' box declares more bytes than the file holds",
                String::from_utf8_lossy(&kind)
            )));
        }
        boxes.push(BoxAt { kind, body, end });
        at = end;
    }
    Ok(boxes)
}

pub(super) fn children(data: &[u8]) -> Result<Vec<(FourCc, &[u8])>, CodecError> {
    let mut boxes = Vec::new();
    let mut siblings = Siblings::new(data);
    while siblings.remaining() > 0 {
        if boxes.len() >= MAX_CHUNKS {
            return Err(damaged("a box holds too many children"));
        }
        boxes.push(siblings.next_box().map_err(fault)?);
    }
    Ok(boxes)
}

fn fault(fault: Fault) -> CodecError {
    match fault {
        Fault::Short => damaged("a header ends before its declared length"),
        Fault::TooShort(kind) | Fault::Overrun(kind) => damaged(format!(
            "the '{}' box declares more bytes than its parent holds",
            String::from_utf8_lossy(&kind)
        )),
    }
}

pub(super) fn child<'a>(data: &'a [u8], kind: &FourCc) -> Result<Option<&'a [u8]>, CodecError> {
    Ok(children(data)?
        .into_iter()
        .find(|(found, _)| found == kind)
        .map(|(_, body)| body))
}

pub(super) fn path<'a>(data: &'a [u8], kinds: &[&FourCc]) -> Result<Option<&'a [u8]>, CodecError> {
    let mut current = data;
    for kind in kinds {
        match child(current, kind)? {
            Some(body) => current = body,
            None => return Ok(None),
        }
    }
    Ok(Some(current))
}

pub(super) fn full_box(body: &[u8]) -> Result<(u8, &[u8]), CodecError> {
    match body {
        [version, _, _, _, rest @ ..] => Ok((*version, rest)),
        _ => Err(damaged("a box is too short for its version")),
    }
}

pub(super) fn sized(fields: &mut Bytes<'_>, version: u8) -> Result<u64, CodecError> {
    if version == 1 {
        fields.u64_be()
    } else {
        fields.u32_be().map(u64::from)
    }
}
