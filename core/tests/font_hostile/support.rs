use std::io::Write;
use std::path::{Path, PathBuf};

use brotli::enc::BrotliEncoderParams;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use iqleb_core::font::{read_font, FontError, FontLimits};

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/fonts")
            .join(name),
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/font_decode")
}

pub fn outcome(bytes: &[u8]) -> String {
    match read_font(bytes, &FontLimits::default()) {
        Ok(_) => "accepted".into(),
        Err(FontError::Refused(refusal)) => refusal.code.to_owned(),
        Err(FontError::Damaged(reason)) => format!("damaged: {reason}"),
        Err(other) => panic!("{other}"),
    }
}

pub fn damaged(bytes: &[u8], reason: &str) {
    let found = outcome(bytes);
    assert!(
        found.starts_with("damaged") && found.contains(reason),
        "{found}"
    );
}

pub fn set_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

pub fn set_u16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

pub fn get_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}

pub fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

pub fn brotli(data: &[u8]) -> Vec<u8> {
    let params = BrotliEncoderParams {
        quality: 5,
        lgwin: 22,
        ..BrotliEncoderParams::default()
    };
    let mut out = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::with_params(&mut out, 4096, &params);
        writer.write_all(data).unwrap();
        writer.flush().unwrap();
    }
    out
}

pub fn pad4(bytes: &mut Vec<u8>) {
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
}

pub struct WoffTable {
    pub tag: [u8; 4],
    pub stored: Vec<u8>,
    pub original: u32,
}

pub fn woff(tables: &[WoffTable]) -> Vec<u8> {
    let directory_end = 44 + 20 * tables.len();
    let mut body = Vec::new();
    let mut entries = Vec::new();
    for table in tables {
        entries.push((directory_end + body.len(), table));
        body.extend_from_slice(&table.stored);
        pad4(&mut body);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"wOFF");
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&((directory_end + body.len()) as u32).to_be_bytes());
    out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    out.extend_from_slice(&[0; 2]);
    let total: u32 = tables.iter().map(|table| table.original).sum();
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&[0; 4 + 20]);
    for (offset, table) in entries {
        out.extend_from_slice(&table.tag);
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(table.stored.len() as u32).to_be_bytes());
        out.extend_from_slice(&table.original.to_be_bytes());
        out.extend_from_slice(&[0; 4]);
    }
    out.extend_from_slice(&body);
    out
}

pub struct Woff2Table {
    pub flags: u8,
    pub tag: [u8; 4],
    pub original: u32,
    pub transformed: Option<u32>,
}

pub fn base128(out: &mut Vec<u8>, value: u32) {
    let mut groups = vec![(value & 0x7F) as u8];
    let mut rest = value >> 7;
    while rest > 0 {
        groups.push((rest & 0x7F) as u8 | 0x80);
        rest >>= 7;
    }
    groups.reverse();
    out.extend_from_slice(&groups);
}

pub fn woff2(tables: &[Woff2Table], stream: &[u8], declared_total: u32) -> Vec<u8> {
    let mut directory = Vec::new();
    for table in tables {
        directory.push(table.flags);
        if table.flags & 0x3F == 63 {
            directory.extend_from_slice(&table.tag);
        }
        base128(&mut directory, table.original);
        if let Some(transformed) = table.transformed {
            base128(&mut directory, transformed);
        }
    }
    let packed = brotli(stream);
    let mut out = Vec::new();
    out.extend_from_slice(b"wOF2");
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    out.extend_from_slice(&[0; 2]);
    out.extend_from_slice(&declared_total.to_be_bytes());
    out.extend_from_slice(&(packed.len() as u32).to_be_bytes());
    out.extend_from_slice(&[0; 4 + 20]);
    out.extend_from_slice(&directory);
    out.extend_from_slice(&packed);
    pad4(&mut out);
    let length = out.len() as u32;
    set_u32(&mut out, 8, length);
    out
}

pub const ARBITRARY: u8 = 63;

pub fn arbitrary(original: u32) -> Woff2Table {
    Woff2Table {
        flags: ARBITRARY,
        tag: *b"abcd",
        original,
        transformed: None,
    }
}

pub type TableData<'a> = &'a [([u8; 4], &'a [u8])];

pub const SINGLE: TableData<'static> = &[(*b"abcd", b"0123456789")];
pub const OTHER: TableData<'static> = &[(*b"efgh", b"zzzzzzzz")];

pub fn collection(members: &[TableData]) -> Vec<u8> {
    build_collection(members, None)
}

pub fn signed_collection(members: &[TableData], signature_length: u32) -> Vec<u8> {
    build_collection(members, Some(signature_length))
}

fn build_collection(members: &[TableData], signature: Option<u32>) -> Vec<u8> {
    let header = 12 + 4 * members.len() + if signature.is_some() { 12 } else { 0 };
    let mut directory_at = header;
    let mut offsets = Vec::new();
    for member in members {
        offsets.push(directory_at as u32);
        directory_at += 12 + 16 * member.len();
    }
    let mut data_at = directory_at;
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf");
    out.extend_from_slice(&(if signature.is_some() { 2_u16 } else { 1 }).to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&(members.len() as u32).to_be_bytes());
    for offset in offsets {
        out.extend_from_slice(&offset.to_be_bytes());
    }
    if let Some(length) = signature {
        out.extend_from_slice(b"DSIG");
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
    }
    for member in members {
        out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
        out.extend_from_slice(&(member.len() as u16).to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        for (tag, data) in member.iter() {
            out.extend_from_slice(tag);
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&(data_at as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            data_at += data.len().next_multiple_of(4);
        }
    }
    for member in members {
        for (_, data) in member.iter() {
            out.extend_from_slice(data);
            pad4(&mut out);
        }
    }
    out
}

pub fn member_directory(bytes: &[u8], index: usize) -> usize {
    get_u32(bytes, 12 + 4 * index) as usize
}

pub fn eot(version: u32, flags: u32, root: &[u8], font: &[u8]) -> Vec<u8> {
    let mut body = vec![0_u8; 20];
    body[18..20].copy_from_slice(&[0x4C, 0x50]);
    body.extend_from_slice(&[0; 44]);
    body.extend_from_slice(&[0; 2]);
    body.extend_from_slice(&[0; 2]);
    for _ in 0..3 {
        body.extend_from_slice(&[0; 4]);
    }
    body.extend_from_slice(&[0; 2]);
    if version >= 0x0002_0001 {
        body.extend_from_slice(&(root.len() as u16).to_le_bytes());
        body.extend_from_slice(root);
    }
    if version == 0x0002_0002 {
        body.extend_from_slice(&[0; 10]);
        body.extend_from_slice(&[0; 2]);
        body.extend_from_slice(&[0; 8]);
    }
    let total = 16 + body.len() + font.len();
    let mut out = Vec::new();
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(font.len() as u32).to_le_bytes());
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(font);
    out
}

pub fn single_font() -> Vec<u8> {
    collection(&[SINGLE])[16..].to_vec()
}

pub fn plain_sfnt(tables: &[([u8; 4], u32, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    for (tag, offset, length) in tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&length.to_be_bytes());
    }
    out.resize(out.len() + 64, 0);
    out
}
