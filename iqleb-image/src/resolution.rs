use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use image::metadata::Orientation;

use crate::jpeg_segments::{self, Marker};
use crate::DecodeFormat;

const INCHES_PER_METRE: f64 = 39.370_078_740_157_48;
const CENTIMETRES_PER_INCH: f64 = 2.54;
const MAX_PNG_CHUNKS_BEFORE_IDAT: usize = 4096;
const MAX_STORED_DPI: f64 = 65_535.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolution {
    pub x: f64,
    pub y: f64,
}

impl Resolution {
    fn per_inch(x: f64, y: f64) -> Option<Self> {
        let usable = |value: f64| value.is_finite() && value > 0.0;
        (usable(x) && usable(y)).then_some(Resolution { x, y })
    }

    fn per_unit(x: f64, y: f64, inches_per_unit: f64) -> Option<Self> {
        Self::per_inch(x / inches_per_unit, y / inches_per_unit)
    }

    pub(crate) fn oriented(self, orientation: Orientation) -> Self {
        match orientation {
            Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH => Resolution {
                x: self.y,
                y: self.x,
            },
            _ => self,
        }
    }

    pub(crate) fn storable(self) -> Option<Self> {
        let usable = |value: f64| (1.0..=MAX_STORED_DPI).contains(&value.round());
        (usable(self.x) && usable(self.y)).then_some(self)
    }

    pub(crate) fn per_metre(self) -> (u32, u32) {
        (
            (self.x * INCHES_PER_METRE).round() as u32,
            (self.y * INCHES_PER_METRE).round() as u32,
        )
    }
}

pub fn read_resolution(path: &Path, page: usize) -> Option<Resolution> {
    read_resolution_as(path, DecodeFormat::from_path(path).ok()?, page)
}

pub(crate) fn read_resolution_as(
    path: &Path,
    format: DecodeFormat,
    page: usize,
) -> Option<Resolution> {
    match format {
        DecodeFormat::Png => read_file(path, png),
        DecodeFormat::Jpeg => read_file(path, jpeg),
        DecodeFormat::Bmp => read_file(path, bmp),
        DecodeFormat::Tiff => crate::tiff_pages::page_resolution(path, page),
        DecodeFormat::Webp
        | DecodeFormat::Gif
        | DecodeFormat::Ico
        | DecodeFormat::Icns
        | DecodeFormat::Tga
        | DecodeFormat::Pnm
        | DecodeFormat::Qoi => None,
    }
}

fn read_file(
    path: &Path,
    read: fn(&mut BufReader<File>) -> Option<Resolution>,
) -> Option<Resolution> {
    read(&mut BufReader::new(File::open(path).ok()?))
}

fn png(reader: &mut (impl Read + Seek)) -> Option<Resolution> {
    let mut signature = [0u8; 8];
    reader.read_exact(&mut signature).ok()?;
    for _ in 0..MAX_PNG_CHUNKS_BEFORE_IDAT {
        let mut head = [0u8; 8];
        reader.read_exact(&mut head).ok()?;
        let length = u32::from_be_bytes(head[..4].try_into().ok()?);
        match &head[4..] {
            b"pHYs" if length == 9 => {
                let mut data = [0u8; 9];
                reader.read_exact(&mut data).ok()?;
                let x = u32::from_be_bytes(data[..4].try_into().ok()?);
                let y = u32::from_be_bytes(data[4..8].try_into().ok()?);
                return (data[8] == 1)
                    .then(|| Resolution::per_unit(f64::from(x), f64::from(y), INCHES_PER_METRE))
                    .flatten();
            }
            b"IDAT" | b"IEND" => return None,
            _ => {
                reader.seek(SeekFrom::Current(i64::from(length) + 4)).ok()?;
            }
        }
    }
    None
}

fn bmp(reader: &mut (impl Read + Seek)) -> Option<Resolution> {
    let mut header = [0u8; 46];
    reader.read_exact(&mut header).ok()?;
    let info_size = u32::from_le_bytes(header[14..18].try_into().ok()?);
    if info_size < 40 {
        return None;
    }
    let x = i32::from_le_bytes(header[38..42].try_into().ok()?);
    let y = i32::from_le_bytes(header[42..46].try_into().ok()?);
    Resolution::per_unit(f64::from(x), f64::from(y), INCHES_PER_METRE)
}

fn jpeg(reader: &mut (impl Read + Seek)) -> Option<Resolution> {
    let mut exif = None;
    let mut jfif = None;
    jpeg_segments::walk(reader, |marker, data| {
        match marker {
            Marker::App(0) if jfif.is_none() => jfif = Some(jfif_density(data)),
            Marker::App(1) if exif.is_none() => {
                if let Some(tiff) = data.strip_prefix(b"Exif\0\0") {
                    exif = Some(tiff_resolution(tiff));
                }
            }
            _ => {}
        }
        true
    })
    .ok()?;
    jfif.flatten().or(exif.flatten())
}

fn jfif_density(data: &[u8]) -> Option<Resolution> {
    let body = data.strip_prefix(b"JFIF\0")?;
    let units = *body.get(2)?;
    let x = f64::from(u16::from_be_bytes([*body.get(3)?, *body.get(4)?]));
    let y = f64::from(u16::from_be_bytes([*body.get(5)?, *body.get(6)?]));
    match units {
        1 => Resolution::per_inch(x, y),
        2 => Resolution::per_unit(x, y, 1.0 / CENTIMETRES_PER_INCH),
        _ => None,
    }
}

pub(crate) fn tiff_unit_resolution(x: f64, y: f64, unit: u16) -> Option<Resolution> {
    match unit {
        2 => Resolution::per_inch(x, y),
        3 => Resolution::per_unit(x, y, 1.0 / CENTIMETRES_PER_INCH),
        _ => None,
    }
}

fn tiff_resolution(tiff: &[u8]) -> Option<Resolution> {
    let big = match tiff.get(..4)? {
        b"II*\0" => false,
        b"MM\0*" => true,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let bytes = [*tiff.get(at)?, *tiff.get(at + 1)?];
        Some(if big {
            u16::from_be_bytes(bytes)
        } else {
            u16::from_le_bytes(bytes)
        })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let bytes: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(bytes)
        } else {
            u32::from_le_bytes(bytes)
        })
    };
    let rational = |entry: usize| -> Option<f64> {
        if u16_at(entry + 2)? != 5 || u32_at(entry + 4)? != 1 {
            return None;
        }
        let at = usize::try_from(u32_at(entry + 8)?).ok()?;
        let denominator = u32_at(at.checked_add(4)?)?;
        let numerator = u32_at(at)?;
        (denominator != 0).then(|| f64::from(numerator) / f64::from(denominator))
    };
    let ifd = usize::try_from(u32_at(4)?).ok()?;
    let count = usize::from(u16_at(ifd)?);
    let (mut x, mut y, mut unit) = (None, None, 2);
    for index in 0..count {
        let entry = ifd.checked_add(2 + index * 12)?;
        match u16_at(entry)? {
            0x011A => x = rational(entry),
            0x011B => y = rational(entry),
            0x0128 if u16_at(entry + 2)? == 3 => unit = u16_at(entry + 8)?,
            _ => {}
        }
    }
    tiff_unit_resolution(x?, y?, unit)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tiff_tests;
