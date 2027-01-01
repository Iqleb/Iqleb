use std::path::Path;

use super::Inspection;
use crate::convert::resources::memory_share;
use crate::font::{self, FontLimits};
use crate::format::{Family, InputFormat};
use crate::IqlebError;

pub(super) fn inspect_font_file(
    input: &Path,
    format: InputFormat,
) -> Result<Inspection, IqlebError> {
    let limits = FontLimits::for_budget(memory_share());
    let bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    limits.check_total(bytes).map_err(|e| e.into_iqleb(input))?;
    let data = std::fs::read(input).map_err(|e| IqlebError::io(input, e))?;
    if matches!(format, InputFormat::Ttc | InputFormat::Otc)
        && font::detect(&data) == Some(font::FontFormat::Collection)
    {
        return Err(IqlebError::FontRefused {
            refusal: "font-collection",
            message: "The file is a font collection, and this inspection reads one font. Convert the file to unpack its fonts (--page all for every font on the command line).".into(),
        });
    }
    let (read_as, parsed) = font::read_font(&data, &limits).map_err(|e| e.into_iqleb(input))?;
    Ok(font_inspection(
        format,
        font::inspect_font(read_as, &parsed),
    ))
}

pub fn inspect_collection(input: &Path) -> Result<Inspection, IqlebError> {
    let format = InputFormat::from_path(input)?;
    let limits = FontLimits::for_budget(memory_share());
    let bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    limits.check_total(bytes).map_err(|e| e.into_iqleb(input))?;
    let data = std::fs::read(input).map_err(|e| IqlebError::io(input, e))?;
    if matches!(
        format,
        InputFormat::Ttc | InputFormat::Otc | InputFormat::Eot
    ) && font::holds_single_font(&data)
    {
        return inspect_font_file(input, format);
    }
    let collection = font::read_collection(&data, &limits).map_err(|e| e.into_iqleb(input))?;
    let first =
        font::read_member(&data, &collection, 0, &limits).map_err(|e| e.into_iqleb(input))?;
    let read_as = if first.is_cff() {
        font::FontFormat::Otf
    } else {
        font::FontFormat::Ttf
    };
    let mut inspection = font::inspect_font(read_as, &first);
    inspection.members = Some(collection.len() as u32);
    inspection.member_fonts = (0..collection.len().min(font::MAX_MEMBER_FONTS))
        .map(|index| {
            font::read_member(&data, &collection, index, &limits)
                .map(|member| font::FontMemberInfo::of(&member))
                .map_err(|e| e.into_iqleb(input))
        })
        .collect::<Result<_, _>>()?;
    Ok(font_inspection(format, inspection))
}

fn font_inspection(format: InputFormat, font: font::FontInspection) -> Inspection {
    Inspection {
        font: Some(font),
        ..Inspection::empty(format, Family::Font)
    }
}
