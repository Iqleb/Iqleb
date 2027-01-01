use serde::Serialize;

use super::names::{self, FAMILY, LICENSE, STYLE, TYPOGRAPHIC_FAMILY, TYPOGRAPHIC_STYLE};
use super::sfnt::{tag_text, Font};
use super::FontFormat;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct FontTableInfo {
    pub tag: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub bytes: u64,
}

pub const MAX_MEMBER_FONTS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct FontMemberInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub style: Option<String>,
    pub outlines: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub glyph_count: Option<u32>,
}

impl FontMemberInfo {
    pub(crate) fn of(font: &Font) -> Self {
        let whole = inspect_font(FontFormat::Ttf, font);
        FontMemberInfo {
            family: whole.family,
            style: whole.style,
            outlines: whole.outlines,
            glyph_count: whole.glyph_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct FontInspection {
    pub format: &'static str,
    pub outlines: &'static str,
    pub variable: bool,
    pub tables: Vec<FontTableInfo>,
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub glyph_count: Option<u32>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub family: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub style: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub license: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub metadata_bytes: Option<u64>,
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub private_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub members: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "ts-export",
        ts(as = "Option<Vec<FontMemberInfo>>", optional)
    )]
    pub member_fonts: Vec<FontMemberInfo>,
}

pub fn inspect_font(format: FontFormat, font: &Font) -> FontInspection {
    let name_table = font.table(b"name");
    let lookup = |ids: &[u16]| name_table.and_then(|table| names::name(table, ids));
    FontInspection {
        format: format.name(),
        outlines: if font.is_cff() { "CFF" } else { "TrueType" },
        variable: font.table(b"fvar").is_some(),
        tables: font
            .tables
            .iter()
            .map(|table| FontTableInfo {
                tag: tag_text(table.tag),
                bytes: table.data.len() as u64,
            })
            .collect(),
        glyph_count: font
            .table(b"maxp")
            .filter(|maxp| maxp.len() >= 6)
            .map(|maxp| u32::from(u16::from_be_bytes([maxp[4], maxp[5]]))),
        family: lookup(&[TYPOGRAPHIC_FAMILY, FAMILY]),
        style: lookup(&[TYPOGRAPHIC_STYLE, STYLE]),
        license: lookup(&[LICENSE]),
        metadata_bytes: font
            .wrapper
            .metadata
            .as_ref()
            .map(|metadata| metadata.len() as u64),
        private_bytes: font
            .wrapper
            .private
            .as_ref()
            .map(|private| private.len() as u64),
        members: None,
        member_fonts: Vec::new(),
    }
}
