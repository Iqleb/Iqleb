use super::*;

#[derive(Clone, Copy)]
pub(in crate::rich_content::pdf) struct Advance {
    pub(in crate::rich_content::pdf) glyph_em: f64,
    pub(in crate::rich_content::pdf) code_len: usize,
    pub(in crate::rich_content::pdf) utf8: bool,
}

pub(in crate::rich_content::pdf) enum FontWidths {
    Estimate,
    Utf8Estimate,
    Composite {
        default: f64,
        spans: Rc<Vec<(u16, u16, f64)>>,
    },
    Standard(standard_widths::StandardWidths, Option<LatinEncoding>),
    Listed {
        first: u32,
        widths: Vec<f64>,
        missing: f64,
    },
}

impl FontWidths {
    pub(in crate::rich_content::pdf) fn code_len(&self) -> usize {
        match self {
            Self::Composite { .. } => 2,
            _ => 1,
        }
    }

    pub(in crate::rich_content::pdf) fn advance_em(&self, text: &str) -> f64 {
        if let Self::Composite { default, spans } = self {
            let mut chars = text.chars();
            let mut total = 0.0;
            while let (Some(high), Some(low)) = (chars.next(), chars.next()) {
                let code = (high as u16) << 8 | low as u16;
                let index = spans.partition_point(|span| span.0 <= code);
                total += index
                    .checked_sub(1)
                    .map(|index| spans[index])
                    .filter(|span| code <= span.1)
                    .map_or(*default, |span| span.2);
            }
            return total;
        }
        text.chars()
            .map(|character| {
                let code = character as u32;
                match self {
                    Self::Utf8Estimate if (0x80..0xC0).contains(&code) => 0.0,
                    Self::Estimate | Self::Utf8Estimate | Self::Composite { .. } => 500.0,
                    Self::Standard(table, encoding) => u8::try_from(code)
                        .ok()
                        .and_then(|byte| match byte {
                            ..0x7F if !encoding.is_some_and(|e| e.remaps_ascii(byte)) => {
                                Some(character)
                            }
                            _ => encoding.and_then(|encoding| encoding.character(byte)),
                        })
                        .and_then(|glyph| table.width(glyph))
                        .map_or(500.0, f64::from),
                    Self::Listed {
                        first,
                        widths,
                        missing,
                    } => code
                        .checked_sub(*first)
                        .and_then(|index| widths.get(index as usize))
                        .copied()
                        .unwrap_or(*missing),
                }
            })
            .sum()
    }
}
