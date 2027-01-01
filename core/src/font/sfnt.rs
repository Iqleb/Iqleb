use super::bytes::{checksum, pad4, put_u16, put_u32, Reader};
use super::error::FontError;
use super::limits::{check_table_bytes, check_table_count, FontLimits, MAX_TABLES};

const CHECKSUM_MAGIC: u32 = 0xB1B0_AFBA;
pub(super) const TRUETYPE: u32 = 0x0001_0000;
pub(super) const OPENTYPE_CFF: u32 = u32::from_be_bytes(*b"OTTO");
pub(super) const APPLE_TRUETYPE: u32 = u32::from_be_bytes(*b"true");
pub(super) const COLLECTION: u32 = u32::from_be_bytes(*b"ttcf");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub tag: [u8; 4],
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wrapper {
    pub version: Option<(u16, u16)>,
    pub metadata: Option<Vec<u8>>,
    pub private: Option<Vec<u8>>,
    pub lost: Vec<super::FontNote>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    pub flavor: u32,
    pub tables: Vec<Table>,
    pub wrapper: Wrapper,
}

pub(super) fn tag_text(tag: [u8; 4]) -> String {
    tag.iter()
        .map(|byte| {
            if (0x20..0x7F).contains(byte) {
                char::from(*byte)
            } else {
                '?'
            }
        })
        .collect()
}

pub(super) fn collection_refusal() -> FontError {
    FontError::refused(
        "font-collection",
        "The file is a font collection. Give it the .ttc or .otc extension to unpack its fonts, one output each.",
    )
}

pub(super) fn check_flavor(flavor: u32) -> Result<(), FontError> {
    match flavor {
        TRUETYPE | OPENTYPE_CFF | APPLE_TRUETYPE => Ok(()),
        COLLECTION => Err(collection_refusal()),
        _ => Err(FontError::damaged("it is not a TrueType or OpenType font")),
    }
}

pub(super) fn check_wrapped_flavor(flavor: u32, container: &str) -> Result<(), FontError> {
    if flavor == COLLECTION {
        return Err(FontError::refused(
            "font-collection",
            format!("The file holds a font collection wrapped as {container}, which Iqleb does not unpack. It unpacks only a collection that is not wrapped."),
        ));
    }
    check_flavor(flavor)
}

impl Font {
    pub fn table(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        self.tables
            .iter()
            .find(|table| &table.tag == tag)
            .map(|table| table.data.as_slice())
    }

    pub fn is_cff(&self) -> bool {
        self.flavor == OPENTYPE_CFF
    }

    pub fn sfnt_size(&self) -> u64 {
        12 + 16 * self.tables.len() as u64
            + self
                .tables
                .iter()
                .map(|table| table.data.len().div_ceil(4) as u64 * 4)
                .sum::<u64>()
    }

    pub fn revision(&self) -> (u16, u16) {
        self.table(b"head")
            .filter(|head| head.len() >= 8)
            .map_or((0, 0), |head| {
                (
                    u16::from_be_bytes([head[4], head[5]]),
                    u16::from_be_bytes([head[6], head[7]]),
                )
            })
    }

    pub fn sorted(mut self) -> Result<Self, FontError> {
        self.tables.sort_by_key(|table| table.tag);
        if let Some(pair) = self
            .tables
            .windows(2)
            .find(|pair| pair[0].tag == pair[1].tag)
        {
            return Err(FontError::damaged(format!(
                "it holds the '{}' table twice",
                tag_text(pair[0].tag)
            )));
        }
        Ok(self)
    }
}

pub fn read_sfnt(data: &[u8], limits: &FontLimits) -> Result<Font, FontError> {
    read_sfnt_at(data, 0, &[], limits)
}

pub(super) fn read_sfnt_at(
    data: &[u8],
    start: usize,
    reserved: &[(usize, usize)],
    limits: &FontLimits,
) -> Result<Font, FontError> {
    let mut reader = Reader::new(
        data.get(start..)
            .ok_or_else(|| FontError::damaged("it ends in the middle of a structure"))?,
    );
    let flavor = reader.u32()?;
    check_flavor(flavor)?;
    let count = usize::from(reader.u16()?);
    check_table_count(count)?;
    reader.take(6)?;
    let directory_end = start + 12 + 16 * count;
    let mut entries = Vec::new();
    let mut total: u64 = 0;
    for _ in 0..count {
        let tag = reader.tag()?;
        reader.u32()?;
        let offset = u64::from(reader.u32()?);
        let length = u64::from(reader.u32()?);
        check_table_bytes(&tag_text(tag), length)?;
        total += length;
        limits.check_total(total)?;
        let in_directory = length > 0
            && std::iter::once(&(start, directory_end))
                .chain(reserved)
                .any(|(from, to)| offset < *to as u64 && offset + length > *from as u64);
        if in_directory || offset + length > data.len() as u64 {
            return Err(FontError::damaged(format!(
                "the '{}' table lies outside the file",
                tag_text(tag)
            )));
        }
        entries.push((tag, offset as usize, length as usize));
    }
    let mut spans: Vec<_> = entries
        .iter()
        .filter(|entry| entry.2 > 0)
        .map(|entry| (entry.1, entry.1 + entry.2, entry.0))
        .collect();
    spans.sort_unstable();
    if let Some(pair) = spans.windows(2).find(|pair| pair[0].1 > pair[1].0) {
        return Err(FontError::damaged(format!(
            "the '{}' and '{}' tables overlap",
            tag_text(pair[0].2),
            tag_text(pair[1].2)
        )));
    }
    let tables = entries
        .into_iter()
        .map(|(tag, offset, length)| Table {
            tag,
            data: data[offset..offset + length].to_vec(),
        })
        .collect();
    Font {
        flavor,
        tables,
        wrapper: Wrapper::default(),
    }
    .sorted()
}

pub fn write_sfnt(font: &Font) -> Vec<u8> {
    let count = font.tables.len();
    let mut out = Vec::new();
    put_u32(&mut out, font.flavor);
    put_u16(&mut out, count as u16);
    let entry_selector = usize::BITS - 1 - count.max(1).leading_zeros();
    let search_range = 16 * (1_usize << entry_selector);
    put_u16(&mut out, search_range as u16);
    put_u16(&mut out, entry_selector as u16);
    put_u16(&mut out, (16 * count - search_range) as u16);
    let layout = data_layout(font);
    let mut offsets = vec![0_usize; count.min(MAX_TABLES)];
    let mut offset = 12 + 16 * count;
    for index in &layout {
        offsets[*index] = offset;
        offset += font.tables[*index].data.len().div_ceil(4) * 4;
    }
    for (index, table) in font.tables.iter().enumerate() {
        out.extend_from_slice(&table.tag);
        put_u32(&mut out, table_checksum(table));
        put_u32(&mut out, offsets[index] as u32);
        put_u32(&mut out, table.data.len() as u32);
    }
    let mut head_at = None;
    for index in layout {
        let table = &font.tables[index];
        if &table.tag == b"head" && table.data.len() >= 12 {
            head_at = Some(out.len() + 8);
        }
        out.extend_from_slice(&table.data);
        pad4(&mut out);
    }
    if let Some(at) = head_at {
        out[at..at + 4].fill(0);
        let adjustment = CHECKSUM_MAGIC.wrapping_sub(checksum(&out));
        out[at..at + 4].copy_from_slice(&adjustment.to_be_bytes());
    }
    out
}

const TRUETYPE_ORDER: [&[u8; 4]; 19] = [
    b"head", b"hhea", b"maxp", b"OS/2", b"hmtx", b"LTSH", b"VDMX", b"hdmx", b"cmap", b"fpgm",
    b"prep", b"cvt ", b"loca", b"glyf", b"kern", b"name", b"post", b"gasp", b"PCLT",
];
const CFF_ORDER: [&[u8; 4]; 8] = [
    b"head", b"hhea", b"maxp", b"OS/2", b"name", b"cmap", b"post", b"CFF ",
];

fn data_layout(font: &Font) -> Vec<usize> {
    let order: &[&[u8; 4]] = if font.table(b"CFF ").is_some() {
        &CFF_ORDER
    } else {
        &TRUETYPE_ORDER
    };
    let rank = |tag: &[u8; 4]| {
        order
            .iter()
            .position(|known| *known == tag)
            .unwrap_or_else(|| {
                if tag == b"DSIG" {
                    usize::MAX
                } else {
                    order.len()
                }
            })
    };
    let mut layout: Vec<usize> = (0..font.tables.len().min(MAX_TABLES)).collect();
    layout.sort_by_key(|index| (rank(&font.tables[*index].tag), font.tables[*index].tag));
    layout
}

pub(super) fn table_checksum(table: &Table) -> u32 {
    if &table.tag == b"head" && table.data.len() >= 12 {
        let mut head = table.data.clone();
        head[8..12].fill(0);
        checksum(&head)
    } else {
        checksum(&table.data)
    }
}
