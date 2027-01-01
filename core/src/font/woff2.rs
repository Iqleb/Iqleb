use std::io::{Read, Write};

use brotli::enc::BrotliEncoderParams;

use super::bytes::{pad4, put_base128, put_u16, put_u32, Reader};
use super::error::FontError;
use super::limits::{
    check_block_bytes, check_table_bytes, check_table_count, FontLimits, MAX_TABLES,
    MAX_TOTAL_BYTES,
};
use super::sfnt::{check_wrapped_flavor, tag_text, Font, Table, Wrapper};
use super::{glyf, hmtx};

pub(super) const SIGNATURE: [u8; 4] = *b"wOF2";
const HEADER_BYTES: usize = 48;
const ARBITRARY_TAG: u8 = 63;

const KNOWN_TAGS: [&[u8; 4]; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm",
    b"glyf", b"loca", b"prep", b"CFF ", b"VORG", b"EBDT", b"EBLC", b"gasp", b"hdmx", b"kern",
    b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC",
    b"JSTF", b"MATH", b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt", b"avar",
    b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar", b"gvar", b"hsty",
    b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat",
    b"Gloc", b"Feat", b"Sill",
];

struct Entry {
    tag: [u8; 4],
    original: u32,
    transformed: Option<u32>,
}

impl Entry {
    fn stored(&self) -> u32 {
        self.transformed.unwrap_or(self.original)
    }
}

fn brotli_decompress(data: &[u8], expected: usize, what: &str) -> Result<Vec<u8>, FontError> {
    let mut out = Vec::with_capacity(expected.min(1 << 20));
    brotli::Decompressor::new(data, 4096)
        .take(expected as u64 + 1)
        .take(MAX_TOTAL_BYTES)
        .read_to_end(&mut out)
        .map_err(|error| FontError::damaged(format!("{what} does not decompress ({error})")))?;
    if out.len() != expected {
        return Err(FontError::damaged(format!(
            "{what} decompresses to {} bytes, not the {expected} it declares",
            out.len()
        )));
    }
    Ok(out)
}

fn brotli_compress(data: &[u8]) -> Result<Vec<u8>, FontError> {
    let params = BrotliEncoderParams {
        quality: if data.len() > (8 << 20) { 9 } else { 11 },
        lgwin: 22,
        mode: brotli::enc::backward_references::BrotliEncoderMode::BROTLI_MODE_FONT,
        size_hint: data.len(),
        ..BrotliEncoderParams::default()
    };
    let mut out = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::with_params(&mut out, 4096, &params);
        writer.write_all(data)?;
        writer.flush()?;
    }
    Ok(out)
}

fn be16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]))
}

pub fn read_woff2(data: &[u8], limits: &FontLimits) -> Result<Font, FontError> {
    let mut reader = Reader::new(data);
    if reader.tag()? != SIGNATURE {
        return Err(FontError::damaged("it is not a WOFF2 file"));
    }
    let flavor = reader.u32()?;
    check_wrapped_flavor(flavor, "WOFF2")?;
    let length = reader.u32()?;
    if length as usize != data.len() {
        return Err(FontError::damaged(format!(
            "its header declares {length} bytes but the file has {}",
            data.len()
        )));
    }
    let count = usize::from(reader.u16()?);
    check_table_count(count)?;
    if reader.u16()? != 0 {
        return Err(FontError::damaged("its reserved header field is not zero"));
    }
    limits.check_total(u64::from(reader.u32()?))?;
    let compressed = reader.u32()? as usize;
    let version = (reader.u16()?, reader.u16()?);
    let meta = (reader.u32()?, reader.u32()?, reader.u32()?);
    let private = (reader.u32()?, reader.u32()?);
    let mut entries = Vec::new();
    let mut stored_total: u64 = 0;
    for _ in 0..count {
        let flags = reader.u8()?;
        let index = flags & 0x3F;
        let tag = if index == ARBITRARY_TAG {
            reader.tag()?
        } else {
            *KNOWN_TAGS[usize::from(index)]
        };
        let version = flags >> 6;
        let original = reader.base128()?;
        let is_outline = &tag == b"glyf" || &tag == b"loca";
        let transformed = match (is_outline, version) {
            (true, 0) => Some(reader.base128()?),
            (true, 3) => None,
            (false, 0) => None,
            (false, 1) if &tag == b"hmtx" => Some(reader.base128()?),
            _ => {
                return Err(FontError::damaged(format!(
                    "the '{}' table uses a transform Iqleb does not know",
                    tag_text(tag)
                )))
            }
        };
        let entry = Entry {
            tag,
            original,
            transformed,
        };
        check_table_bytes(
            &tag_text(tag),
            u64::from(entry.original.max(entry.stored())),
        )?;
        stored_total += u64::from(entry.stored());
        limits.check_total(stored_total)?;
        entries.push(entry);
    }
    let stream_start = reader.position();
    let stream_end = stream_start
        .checked_add(compressed)
        .filter(|end| *end <= data.len())
        .ok_or_else(|| FontError::damaged("the compressed table data lies outside the file"))?;
    let stream = brotli_decompress(
        &data[stream_start..stream_end],
        stored_total as usize,
        "the table data",
    )?;

    let mut slices = Vec::new();
    let mut at = 0_usize;
    for entry in &entries {
        let size = entry.stored() as usize;
        slices.push(&stream[at..at + size]);
        at += size;
    }
    let position = |tag: &[u8; 4]| entries.iter().position(|entry| &entry.tag == tag);
    let mut rebuilt: Vec<Option<Vec<u8>>> = vec![None; count.min(MAX_TABLES)];
    let mut x_min: Option<Vec<i16>> = None;
    if let Some(glyf_at) = position(b"glyf") {
        if entries[glyf_at].transformed.is_some() {
            let loca_at = position(b"loca")
                .filter(|index| *index > glyf_at && entries[*index].transformed == Some(0))
                .ok_or_else(|| {
                    FontError::damaged(
                        "a transformed glyf table has no transformed loca table after it",
                    )
                })?;
            let outcome = glyf::reconstruct(slices[glyf_at])?;
            if outcome.loca.len() != entries[loca_at].original as usize {
                return Err(FontError::damaged(
                    "the rebuilt loca table differs in size from the directory",
                ));
            }
            x_min = Some(outcome.x_min);
            rebuilt[glyf_at] = Some(outcome.glyf);
            rebuilt[loca_at] = Some(outcome.loca);
        }
    }
    if let Some(hmtx_at) = position(b"hmtx") {
        if entries[hmtx_at].transformed.is_some() {
            let head_glyphs = position(b"maxp")
                .and_then(|index| be16(slices[index], 4))
                .ok_or_else(|| FontError::damaged("the maxp table is missing or short"))?;
            let metrics = position(b"hhea")
                .and_then(|index| be16(slices[index], 34))
                .ok_or_else(|| FontError::damaged("the hhea table is missing or short"))?;
            let x_min = x_min
                .as_deref()
                .ok_or_else(|| FontError::damaged("a transformed hmtx needs a transformed glyf"))?;
            let table = hmtx::reconstruct(
                slices[hmtx_at],
                usize::from(head_glyphs),
                usize::from(metrics),
                x_min,
            )?;
            if table.len() != entries[hmtx_at].original as usize {
                return Err(FontError::damaged(
                    "the rebuilt hmtx table differs in size from the directory",
                ));
            }
            rebuilt[hmtx_at] = Some(table);
        }
    }
    let mut tables = Vec::new();
    let mut total: u64 = 0;
    for (index, entry) in entries.iter().enumerate() {
        let table = match rebuilt[index].take() {
            Some(table) => table,
            None if entry.transformed.is_some() => {
                return Err(FontError::damaged(
                    "a transformed table could not be rebuilt",
                ))
            }
            None => slices[index].to_vec(),
        };
        check_table_bytes(&tag_text(entry.tag), table.len() as u64)?;
        total += table.len() as u64;
        limits.check_total(total)?;
        tables.push(Table {
            tag: entry.tag,
            data: table,
        });
    }
    let floor = (stream_end + 3) & !3;
    let block = |offset: u32, length: u32, what: &str| -> Result<Option<&[u8]>, FontError> {
        if length == 0 {
            return Ok(None);
        }
        let start = offset as usize;
        let end = start.saturating_add(length as usize);
        if start < floor || end > data.len() || !start.is_multiple_of(4) {
            return Err(FontError::damaged(format!(
                "the {what} lies outside the file"
            )));
        }
        Ok(Some(&data[start..end]))
    };
    let meta_block = block(meta.0, meta.1, "extended metadata")?;
    let private_block = block(private.0, private.1, "private data")?;
    if meta.1 > 0 && private.1 > 0 {
        let (meta_end, private_end) = (
            meta.0 as usize + meta.1 as usize,
            private.0 as usize + private.1 as usize,
        );
        if (meta.0 as usize) < private_end && (private.0 as usize) < meta_end {
            return Err(FontError::damaged(
                "the extended metadata and private data overlap",
            ));
        }
    }
    let metadata = match meta_block {
        Some(packed) => {
            check_block_bytes("extended metadata", u64::from(meta.2))?;
            Some(brotli_decompress(
                packed,
                meta.2 as usize,
                "the extended metadata",
            )?)
        }
        None => None,
    };
    let private = private_block.map(<[u8]>::to_vec);
    check_block_bytes(
        "private data",
        private.as_ref().map_or(0, |p| p.len() as u64),
    )?;
    Font {
        flavor,
        tables,
        wrapper: Wrapper {
            version: Some(version),
            metadata,
            private,
            lost: Vec::new(),
        },
    }
    .sorted()
}

fn directory_order(font: &Font) -> Vec<usize> {
    let mut order: Vec<usize> = (0..font.tables.len().min(MAX_TABLES)).collect();
    if let Some(loca) = order
        .iter()
        .position(|index| &font.tables[*index].tag == b"loca")
    {
        let loca = order.remove(loca);
        match order
            .iter()
            .position(|index| &font.tables[*index].tag == b"glyf")
        {
            Some(glyf) => order.insert(glyf + 1, loca),
            None => order.insert(loca.min(order.len()), loca),
        }
    }
    order
}

fn outline_transform(font: &Font) -> Option<Vec<u8>> {
    if font.is_cff() {
        return None;
    }
    let head = font.table(b"head")?;
    let maxp = font.table(b"maxp")?;
    let index_format = be16(head, 50)?;
    let glyphs = usize::from(be16(maxp, 4)?);
    glyf::transform(
        font.table(b"glyf")?,
        font.table(b"loca")?,
        glyphs,
        index_format,
    )
}

pub fn write_woff2(font: &Font) -> Result<Vec<u8>, FontError> {
    let order = directory_order(font);
    let transformed = outline_transform(font);
    let mut directory = Vec::new();
    let mut stream = Vec::new();
    for index in &order {
        let table = &font.tables[*index];
        let known = KNOWN_TAGS.iter().position(|tag| **tag == table.tag);
        let outline = &table.tag == b"glyf" || &table.tag == b"loca";
        let version: u8 = match (outline, transformed.is_some()) {
            (true, true) => 0,
            (true, false) => 3,
            _ => 0,
        };
        directory.push(known.map_or(ARBITRARY_TAG, |position| position as u8) | (version << 6));
        if known.is_none() {
            directory.extend_from_slice(&table.tag);
        }
        put_base128(&mut directory, table.data.len() as u32);
        match (&table.tag, &transformed) {
            (b"glyf", Some(data)) => {
                put_base128(&mut directory, data.len() as u32);
                stream.extend_from_slice(data);
            }
            (b"loca", Some(_)) => put_base128(&mut directory, 0),
            _ => stream.extend_from_slice(&table.data),
        }
    }
    let packed = brotli_compress(&stream)?;
    let mut tail = Vec::new();
    let mut meta = (0_u32, 0_u32, 0_u32);
    let mut private = (0_u32, 0_u32);
    let body_end = HEADER_BYTES + directory.len() + packed.len();
    let mut cursor = (body_end + 3) & !3;
    if let Some(metadata) = &font.wrapper.metadata {
        let compressed = brotli_compress(metadata)?;
        meta = (
            cursor as u32,
            compressed.len() as u32,
            metadata.len() as u32,
        );
        tail.extend_from_slice(&compressed);
        cursor += compressed.len();
        if font.wrapper.private.is_some() {
            pad4(&mut tail);
            cursor = (cursor + 3) & !3;
        }
    }
    if let Some(data) = &font.wrapper.private {
        private = (cursor as u32, data.len() as u32);
        tail.extend_from_slice(data);
    }
    let (major, minor) = font.wrapper.version.unwrap_or_else(|| font.revision());
    let mut out = Vec::new();
    out.extend_from_slice(&SIGNATURE);
    put_u32(&mut out, font.flavor);
    put_u32(&mut out, 0);
    put_u16(&mut out, order.len() as u16);
    put_u16(&mut out, 0);
    put_u32(&mut out, font.sfnt_size() as u32);
    put_u32(&mut out, packed.len() as u32);
    put_u16(&mut out, major);
    put_u16(&mut out, minor);
    put_u32(&mut out, meta.0);
    put_u32(&mut out, meta.1);
    put_u32(&mut out, meta.2);
    put_u32(&mut out, private.0);
    put_u32(&mut out, private.1);
    out.extend_from_slice(&directory);
    out.extend_from_slice(&packed);
    pad4(&mut out);
    out.extend_from_slice(&tail);
    let total = out.len() as u32;
    out[8..12].copy_from_slice(&total.to_be_bytes());
    Ok(out)
}
