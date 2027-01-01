use std::io::{self, BufRead, Read};

const MAX_SEGMENT_BYTES: usize = u16::MAX as usize - 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Marker {
    StartOfFrame(u8),
    App(u8),
    Comment,
    Other(u8),
}

impl Marker {
    fn of(byte: u8) -> Self {
        match byte {
            0xC4 | 0xC8 | 0xCC => Marker::Other(byte),
            0xC0..=0xCF => Marker::StartOfFrame(byte),
            0xE0..=0xEF => Marker::App(byte - 0xE0),
            0xFE => Marker::Comment,
            _ => Marker::Other(byte),
        }
    }

    pub(crate) fn byte(self) -> u8 {
        match self {
            Marker::StartOfFrame(byte) | Marker::Other(byte) => byte,
            Marker::App(n) => 0xE0 + n,
            Marker::Comment => 0xFE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    StartOfScan,
    EndOfImage,
    Visitor,
}

const SOI: u8 = 0xD8;
const EOI: u8 = 0xD9;
const SOS: u8 = 0xDA;

pub(crate) fn walk<R: Read>(
    reader: &mut R,
    visit: impl FnMut(Marker, &[u8]) -> bool,
) -> io::Result<Stop> {
    walk_with(reader, None, visit)
}

pub(crate) fn walk_scans<R: BufRead>(
    reader: &mut R,
    visit: impl FnMut(Marker, &[u8]) -> bool,
) -> io::Result<Stop> {
    walk_with(reader, Some(marker_after_scan), visit)
}

fn walk_with<R: Read>(
    reader: &mut R,
    after_scan: Option<fn(&mut R) -> io::Result<u8>>,
    mut visit: impl FnMut(Marker, &[u8]) -> bool,
) -> io::Result<Stop> {
    let mut head = [0u8; 2];
    reader.read_exact(&mut head)?;
    if head != [0xFF, SOI] {
        return Err(invalid("missing start-of-image marker"));
    }
    let mut data = Vec::new();
    let mut marker = next_marker(reader)?;
    loop {
        match marker {
            EOI => return Ok(Stop::EndOfImage),
            SOS if after_scan.is_none() => return Ok(Stop::StartOfScan),
            0x01 | 0xD0..=0xD7 => {
                marker = next_marker(reader)?;
                continue;
            }
            _ => {}
        }
        let mut length = [0u8; 2];
        reader.read_exact(&mut length)?;
        let length = usize::from(u16::from_be_bytes(length));
        if length < 2 {
            return Err(invalid("segment length below two bytes"));
        }
        data.resize((length - 2).min(MAX_SEGMENT_BYTES), 0);
        reader.read_exact(&mut data)?;
        if !visit(Marker::of(marker), &data) {
            return Ok(Stop::Visitor);
        }
        marker = match after_scan {
            Some(skip) if marker == SOS => skip(reader)?,
            _ => next_marker(reader)?,
        };
    }
}

fn marker_after_scan<R: BufRead>(reader: &mut R) -> io::Result<u8> {
    loop {
        let buffered = reader.fill_buf()?;
        if buffered.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let Some(at) = buffered.iter().position(|byte| *byte == 0xFF) else {
            let length = buffered.len();
            reader.consume(length);
            continue;
        };
        reader.consume(at + 1);
        let mut byte = [0u8; 1];
        while {
            reader.read_exact(&mut byte)?;
            byte[0] == 0xFF
        } {}
        if byte[0] != 0 && !(0xD0..=0xD7).contains(&byte[0]) {
            return Ok(byte[0]);
        }
    }
}

pub(crate) fn first_scan_omits_components(reader: &mut impl Read) -> bool {
    let mut components = 0;
    let walked = walk(reader, |marker, data| {
        if let Marker::StartOfFrame(0xC0 | 0xC1) = marker {
            components = data.get(5).copied().unwrap_or(0);
        }
        true
    });
    let mut scan = [0u8; 3];
    matches!(walked, Ok(Stop::StartOfScan))
        && reader.read_exact(&mut scan).is_ok()
        && scan[2] < components
}

fn frame_family(byte: u8) -> &'static str {
    match byte {
        0xC3 => "lossless",
        0xC5..=0xC7 => "differential",
        0xC9..=0xCB | 0xCD..=0xCF => "arithmetic-coded",
        _ => "",
    }
}

pub(crate) fn unsupported_frame(reader: &mut impl Read) -> Option<String> {
    let mut variant = None;
    let _ = walk(reader, |marker, data| {
        let Marker::StartOfFrame(byte) = marker else {
            return true;
        };
        variant = match frame_family(byte) {
            "" => sampling_limit(data, true)
                .map(|limit| format!("{limit} in its JPEG data is unsupported")),
            "lossless" => None,
            family => Some(format!("{family} JPEG compression is unsupported")),
        };
        false
    });
    variant
}

pub(crate) fn unsupported_variant(reader: &mut impl Read, pixels: bool) -> Option<String> {
    let mut variant = None;
    let _ = walk(reader, |marker, data| {
        let Marker::StartOfFrame(byte) = marker else {
            return true;
        };
        let name = match byte {
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => frame_family(byte),
            0xC1 | 0xC2 => extended_limit(data, pixels).unwrap_or(""),
            0xC0 => sampling_limit(data, pixels).unwrap_or(""),
            _ => "",
        };
        if !name.is_empty() {
            variant = Some(format!("{name} (SOF{})", byte - 0xC0));
        }
        false
    });
    variant
}

fn extended_limit(data: &[u8], pixels: bool) -> Option<&'static str> {
    if data.first() == Some(&12) {
        return Some("12-bit precision");
    }
    sampling_limit(data, pixels)
}

fn sampling_limit(data: &[u8], pixels: bool) -> Option<&'static str> {
    let count = usize::from(*data.get(5)?);
    let packed: Vec<u8> = data
        .get(6..6 + 3 * count)?
        .chunks(3)
        .map(|c| c[1])
        .collect();
    let valid = |factor: u8| (1..=4).contains(&factor);
    if !packed.iter().all(|p| valid(p >> 4) && valid(p & 15)) {
        return None;
    }
    if packed.iter().any(|p| p >> 4 == 3) {
        return Some("sampling factor 3");
    }
    let first = packed.first()? >> 4;
    (pixels && packed.iter().any(|p| p >> 4 > first))
        .then_some("chroma sampled finer than luma across the image")
}

fn next_marker(reader: &mut impl Read) -> io::Result<u8> {
    let mut byte = [0u8; 1];
    reader.read_exact(&mut byte)?;
    if byte[0] != 0xFF {
        return Err(invalid("expected a marker"));
    }
    while byte[0] == 0xFF {
        reader.read_exact(&mut byte)?;
    }
    Ok(byte[0])
}

fn invalid(message: &str) -> io::Error {
    crate::own_io(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests;
