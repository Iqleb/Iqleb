use std::path::{Path, PathBuf};

use iqleb_core::font::{read_font, write_font, Font, FontFormat, FontLimits};

pub fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/fonts")
        .join(name)
}

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn read(bytes: &[u8]) -> Font {
    read_font(bytes, &FontLimits::default()).unwrap().1
}

pub fn read_fixture(name: &str) -> Font {
    read(&fixture(name))
}

pub fn write(font: &Font, to: FontFormat) -> Vec<u8> {
    write_font(font, to).unwrap()
}

pub fn tables(font: &Font) -> Vec<([u8; 4], Vec<u8>)> {
    font.tables
        .iter()
        .map(|table| (table.tag, table.data.clone()))
        .collect()
}

fn read_base128(data: &[u8], at: &mut usize) -> u32 {
    let mut value = 0_u32;
    loop {
        let byte = data[*at];
        *at += 1;
        value = (value << 7) | u32::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return value;
        }
    }
}

const KNOWN: [&[u8; 4]; 12] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm",
    b"glyf", b"loca",
];

pub struct Entry {
    pub flags: u8,
    pub tag: [u8; 4],
    pub original: u32,
    pub transformed: Option<u32>,
}

pub fn directory(woff2: &[u8]) -> (Vec<Entry>, usize) {
    let count = u16::from_be_bytes([woff2[12], woff2[13]]);
    let mut at = 48;
    let mut entries = Vec::new();
    for _ in 0..count {
        let flags = woff2[at];
        at += 1;
        let index = usize::from(flags & 0x3F);
        let tag = if index == 63 {
            at += 4;
            woff2[at - 4..at].try_into().unwrap()
        } else {
            KNOWN.get(index).map_or([0; 4], |tag| **tag)
        };
        let original = read_base128(woff2, &mut at);
        let outline = &tag == b"glyf" || &tag == b"loca";
        let version = flags >> 6;
        let transformed = ((outline && version == 0) || (!outline && version != 0))
            .then(|| read_base128(woff2, &mut at));
        entries.push(Entry {
            flags,
            tag,
            original,
            transformed,
        });
    }
    (entries, at)
}

pub fn outline_versions(woff2: &[u8]) -> (Option<u8>, Option<u8>) {
    let (entries, _) = directory(woff2);
    let version = |tag| {
        entries
            .iter()
            .find(|entry| &entry.tag == tag)
            .map(|entry| entry.flags >> 6)
    };
    (version(b"glyf"), version(b"loca"))
}
