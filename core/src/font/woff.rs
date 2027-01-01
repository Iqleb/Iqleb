use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use super::bytes::{pad4, put_u16, put_u32, Reader};
use super::error::FontError;
use super::limits::{
    check_block_bytes, check_table_bytes, check_table_count, FontLimits, MAX_TOTAL_BYTES,
};
use super::sfnt::{check_wrapped_flavor, table_checksum, tag_text, Font, Table, Wrapper};

pub(super) const SIGNATURE: [u8; 4] = *b"wOFF";
const HEADER_BYTES: usize = 44;
const ENTRY_BYTES: usize = 20;

pub(super) fn inflate(data: &[u8], expected: usize, what: &str) -> Result<Vec<u8>, FontError> {
    let mut out = Vec::with_capacity(expected.min(1 << 20));
    ZlibDecoder::new(data)
        .take(expected as u64 + 1)
        .take(MAX_TOTAL_BYTES)
        .read_to_end(&mut out)
        .map_err(|error| FontError::damaged(format!("{what} does not inflate ({error})")))?;
    if out.len() != expected {
        return Err(FontError::damaged(format!(
            "{what} inflates to {} bytes, not the {expected} it declares",
            out.len()
        )));
    }
    Ok(out)
}

fn deflate(data: &[u8]) -> Result<Vec<u8>, FontError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

fn block(
    data: &[u8],
    offset: u32,
    length: u32,
    what: &str,
    floor: usize,
) -> Result<Option<(usize, usize)>, FontError> {
    if length == 0 {
        if offset != 0 {
            return Err(FontError::damaged(format!(
                "the {what} has an offset but no length"
            )));
        }
        return Ok(None);
    }
    let start = offset as usize;
    let end = start.saturating_add(length as usize);
    if start < floor || end > data.len() || !start.is_multiple_of(4) {
        return Err(FontError::damaged(format!(
            "the {what} lies outside the file"
        )));
    }
    Ok(Some((start, end)))
}

pub fn read_woff(data: &[u8], limits: &FontLimits) -> Result<Font, FontError> {
    let mut reader = Reader::new(data);
    if reader.tag()? != SIGNATURE {
        return Err(FontError::damaged("it is not a WOFF file"));
    }
    let flavor = reader.u32()?;
    check_wrapped_flavor(flavor, "WOFF")?;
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
    let total_sfnt = u64::from(reader.u32()?);
    limits.check_total(total_sfnt)?;
    let version = (reader.u16()?, reader.u16()?);
    let meta = (reader.u32()?, reader.u32()?, reader.u32()?);
    let private = (reader.u32()?, reader.u32()?);
    let directory_end = HEADER_BYTES + ENTRY_BYTES * count;
    if directory_end > data.len() {
        return Err(FontError::damaged("its table directory is cut short"));
    }
    let mut entries = Vec::new();
    let mut total: u64 = 0;
    for _ in 0..count {
        let tag = reader.tag()?;
        let offset = reader.u32()?;
        let packed = reader.u32()?;
        let original = reader.u32()?;
        reader.u32()?;
        check_table_bytes(&tag_text(tag), u64::from(original))?;
        total += u64::from(original);
        limits.check_total(total)?;
        if packed > original {
            return Err(FontError::damaged(format!(
                "the '{}' table is larger packed than unpacked",
                tag_text(tag)
            )));
        }
        let span = if packed == 0 && offset as usize <= data.len() {
            None
        } else {
            block(data, offset, packed, "table data", directory_end)?
        };
        entries.push((tag, span, packed as usize, original as usize));
    }
    let meta_span = block(data, meta.0, meta.1, "extended metadata", directory_end)?;
    let private_span = block(data, private.0, private.1, "private data", directory_end)?;
    let mut spans: Vec<_> = entries
        .iter()
        .filter_map(|entry| entry.1.map(|span| (span, entry.0)))
        .chain(meta_span.map(|span| (span, *b"META")))
        .chain(private_span.map(|span| (span, *b"PRIV")))
        .collect();
    spans.sort_unstable();
    if let Some(pair) = spans.windows(2).find(|pair| pair[0].0 .1 > pair[1].0 .0) {
        return Err(FontError::damaged(format!(
            "the '{}' and '{}' blocks overlap",
            tag_text(pair[0].1),
            tag_text(pair[1].1)
        )));
    }
    let mut tables = Vec::new();
    for (tag, span, packed, original) in entries {
        let name = format!("the '{}' table", tag_text(tag));
        let data = match span {
            None if original == 0 => Vec::new(),
            None => return Err(FontError::damaged(format!("{name} has no data"))),
            Some((start, end)) if packed == original => data[start..end].to_vec(),
            Some((start, end)) => inflate(&data[start..end], original, &name)?,
        };
        tables.push(Table { tag, data });
    }
    let metadata = match meta_span {
        Some((start, end)) => {
            check_block_bytes("extended metadata", u64::from(meta.2))?;
            Some(inflate(
                &data[start..end],
                meta.2 as usize,
                "the extended metadata",
            )?)
        }
        None => None,
    };
    let private = private_span.map(|(start, end)| data[start..end].to_vec());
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

pub fn write_woff(font: &Font) -> Result<Vec<u8>, FontError> {
    let count = font.tables.len();
    let directory_end = HEADER_BYTES + ENTRY_BYTES * count;
    let mut body = Vec::new();
    let mut entries = Vec::new();
    for table in &font.tables {
        let packed = deflate(&table.data)?;
        let stored: &[u8] = if packed.len() < table.data.len() {
            &packed
        } else {
            &table.data
        };
        entries.push((
            table.tag,
            (directory_end + body.len()) as u32,
            stored.len() as u32,
            table.data.len() as u32,
            table_checksum(table),
        ));
        body.extend_from_slice(stored);
        pad4(&mut body);
    }
    let mut meta = (0_u32, 0_u32, 0_u32);
    if let Some(metadata) = &font.wrapper.metadata {
        let packed = deflate(metadata)?;
        meta = (
            (directory_end + body.len()) as u32,
            packed.len() as u32,
            metadata.len() as u32,
        );
        body.extend_from_slice(&packed);
        if font.wrapper.private.is_some() {
            pad4(&mut body);
        }
    }
    let mut private = (0_u32, 0_u32);
    if let Some(data) = &font.wrapper.private {
        private = ((directory_end + body.len()) as u32, data.len() as u32);
        body.extend_from_slice(data);
    }
    let (major, minor) = font.wrapper.version.unwrap_or_else(|| font.revision());
    let mut out = Vec::new();
    out.extend_from_slice(&SIGNATURE);
    put_u32(&mut out, font.flavor);
    put_u32(&mut out, (directory_end + body.len()) as u32);
    put_u16(&mut out, count as u16);
    put_u16(&mut out, 0);
    put_u32(&mut out, font.sfnt_size() as u32);
    put_u16(&mut out, major);
    put_u16(&mut out, minor);
    put_u32(&mut out, meta.0);
    put_u32(&mut out, meta.1);
    put_u32(&mut out, meta.2);
    put_u32(&mut out, private.0);
    put_u32(&mut out, private.1);
    for (tag, offset, packed, original, sum) in entries {
        out.extend_from_slice(&tag);
        put_u32(&mut out, offset);
        put_u32(&mut out, packed);
        put_u32(&mut out, original);
        put_u32(&mut out, sum);
    }
    out.extend_from_slice(&body);
    Ok(out)
}
