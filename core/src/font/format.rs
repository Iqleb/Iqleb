use super::{eot, sfnt, woff, woff2};
use super::{read_collection, Font, FontError, FontLimits, FontNote};
use crate::format::OutputFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontFormat {
    Ttf,
    Otf,
    Woff,
    Woff2,
    Eot,
    Collection,
}

impl FontFormat {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ttf => "ttf",
            Self::Otf => "otf",
            Self::Woff => "woff",
            Self::Woff2 => "woff2",
            Self::Eot => "eot",
            Self::Collection => "ttc",
        }
    }

    pub fn from_output(format: OutputFormat) -> Option<Self> {
        match format {
            OutputFormat::Ttf => Some(Self::Ttf),
            OutputFormat::Otf => Some(Self::Otf),
            OutputFormat::Woff => Some(Self::Woff),
            OutputFormat::Woff2 => Some(Self::Woff2),
            _ => None,
        }
    }
}

pub fn detect(data: &[u8]) -> Option<FontFormat> {
    match data.get(..4)? {
        b"wOFF" => Some(FontFormat::Woff),
        b"wOF2" => Some(FontFormat::Woff2),
        b"OTTO" => Some(FontFormat::Otf),
        b"ttcf" => Some(FontFormat::Collection),
        [0, 1, 0, 0] | b"true" => Some(FontFormat::Ttf),
        _ if eot::looks_like_eot(data) => Some(FontFormat::Eot),
        _ => None,
    }
}

pub(crate) fn holds_single_font(data: &[u8]) -> bool {
    detect(data).is_some_and(|format| format != FontFormat::Collection)
}

pub fn read_font(data: &[u8], limits: &FontLimits) -> Result<(FontFormat, Font), FontError> {
    let format = detect(data).ok_or_else(|| FontError::Damaged("it is not a font file".into()))?;
    let font = match format {
        FontFormat::Woff => woff::read_woff(data, limits)?,
        FontFormat::Woff2 => woff2::read_woff2(data, limits)?,
        FontFormat::Ttf | FontFormat::Otf => sfnt::read_sfnt(data, limits)?,
        FontFormat::Eot => eot::read_eot(data, limits)?,
        FontFormat::Collection => return Err(sfnt::collection_refusal()),
    };
    let format = match format {
        FontFormat::Ttf | FontFormat::Otf | FontFormat::Eot if font.is_cff() => FontFormat::Otf,
        FontFormat::Ttf | FontFormat::Otf | FontFormat::Eot => FontFormat::Ttf,
        wrapped => wrapped,
    };
    Ok((format, font))
}

pub fn write_font(font: &Font, to: FontFormat) -> Result<Vec<u8>, FontError> {
    match to {
        FontFormat::Woff => woff::write_woff(font),
        FontFormat::Woff2 => woff2::write_woff2(font),
        FontFormat::Eot | FontFormat::Collection => Err(FontError::refused(
            "font-input-only",
            format!("Iqleb reads .{} files and does not write them.", to.name()),
        )),
        FontFormat::Ttf | FontFormat::Otf => {
            if font.is_cff() != (to == FontFormat::Otf) {
                return Err(outline_mismatch(font, to));
            }
            Ok(sfnt::write_sfnt(font))
        }
    }
}

fn outline_mismatch(font: &Font, to: FontFormat) -> FontError {
    let (has, wants, instead) = if font.is_cff() {
        ("CFF", "TrueType", "an OpenType (.otf) file, WOFF or WOFF2")
    } else {
        ("TrueType", "CFF", "a TrueType (.ttf) file, WOFF or WOFF2")
    };
    FontError::refused(
        "font-outline-mismatch",
        format!(
            "The font has {has} outlines but a .{} file holds {wants} outlines, and Iqleb does not convert between them. Convert to {instead} instead.",
            to.name()
        ),
    )
}

pub fn member_count(input: &std::path::Path) -> Result<usize, crate::IqlebError> {
    let limits = FontLimits::for_budget(crate::convert::resources::memory_share());
    let bytes = std::fs::metadata(input)
        .map_err(|e| crate::IqlebError::io(input, e))?
        .len();
    limits.check_total(bytes).map_err(|e| e.into_iqleb(input))?;
    let data = std::fs::read(input).map_err(|e| crate::IqlebError::io(input, e))?;
    if holds_single_font(&data) {
        return Ok(1);
    }
    read_collection(&data, &limits)
        .map(|collection| collection.len())
        .map_err(|e| e.into_iqleb(input))
}

pub fn dropped_notes(font: &Font, to: FontFormat) -> Vec<FontNote> {
    let mut notes = font.wrapper.lost.clone();
    if matches!(to, FontFormat::Woff | FontFormat::Woff2) {
        return notes;
    }
    if font.wrapper.metadata.is_some() {
        notes.push(FontNote::MetadataDropped);
    }
    if font.wrapper.private.is_some() {
        notes.push(FontNote::PrivateDataDropped);
    }
    notes
}
