use super::bytes::Reader;
use super::error::FontError;

pub(super) fn reconstruct(
    data: &[u8],
    glyphs: usize,
    metrics: usize,
    x_min: &[i16],
) -> Result<Vec<u8>, FontError> {
    if metrics == 0 || metrics > glyphs || x_min.len() != glyphs {
        return Err(FontError::damaged(
            "the horizontal metrics do not match the glyph count",
        ));
    }
    let mut reader = Reader::new(data);
    let flags = reader.u8()?;
    if flags & 0b11 == 0 || flags & !0b11 != 0 {
        return Err(FontError::damaged("the transformed hmtx flags are invalid"));
    }
    let mut advances = Vec::new();
    for _ in 0..metrics {
        advances.push(reader.u16()?);
    }
    let mut bearings = Vec::new();
    for (glyph, min) in x_min.iter().enumerate() {
        let omitted = if glyph < metrics {
            flags & 1 != 0
        } else {
            flags & 2 != 0
        };
        bearings.push(if omitted { *min } else { reader.i16()? });
    }
    if reader.position() != data.len() {
        return Err(FontError::damaged(
            "the transformed hmtx has bytes after its arrays",
        ));
    }
    let mut out = Vec::new();
    for glyph in 0..glyphs {
        if glyph < metrics {
            out.extend_from_slice(&advances[glyph].to_be_bytes());
        }
        out.extend_from_slice(&bearings[glyph].to_be_bytes());
    }
    Ok(out)
}
