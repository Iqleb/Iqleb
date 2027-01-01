use crate::support::{ensure, with_conversions, Rng};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

const GLYPHS: u16 = 1_000;
const POINTS: u16 = 16;
const CHECKSUM_MAGIC: u32 = 0xB1B0_AFBA;

type Table = (&'static [u8; 4], Vec<u8>);

pub fn font_ttf() -> PathBuf {
    ensure("font.ttf", write_ttf)
}

pub fn font_otf() -> PathBuf {
    ensure("font.otf", write_otf)
}

pub fn truetype_fixtures() -> Vec<(&'static str, PathBuf)> {
    with_conversions("ttf", font_ttf(), "font-ttf", &truetype_targets())
}

pub fn cff_fixtures() -> Vec<(&'static str, PathBuf)> {
    with_conversions("otf", font_otf(), "font-otf", &cff_targets())
}

pub fn truetype_targets() -> [OutputFormat; 3] {
    [OutputFormat::Ttf, OutputFormat::Woff, OutputFormat::Woff2]
}

pub fn cff_targets() -> [OutputFormat; 3] {
    [OutputFormat::Otf, OutputFormat::Woff, OutputFormat::Woff2]
}

fn words(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn head() -> Vec<u8> {
    let mut out = longs(&[0x0001_0000, 0x0001_0000, 0, 0x5F0F_3CF5]);
    out.extend(words(&[0, 1_000]));
    out.extend([0; 16]);
    out.extend(words(&[0, 0, 1_000, 1_000, 0, 8, 2, 1, 0]));
    out
}

fn hhea() -> Vec<u8> {
    let mut out = longs(&[0x0001_0000]);
    out.extend(words(&[
        800,
        200u16.wrapping_neg(),
        0,
        1_000,
        0,
        0,
        1_000,
        1,
    ]));
    out.extend([0; 14]);
    out.extend(words(&[GLYPHS]));
    out
}

fn shared_tables() -> Vec<Table> {
    let mut cmap = words(&[0, 1, 3, 10]);
    cmap.extend(longs(&[12]));
    cmap.extend(words(&[12, 0]));
    cmap.extend(longs(&[28, 0, 1, 0x100, 0x100 + u32::from(GLYPHS) - 2, 1]));
    let mut post = longs(&[0x0003_0000]);
    post.resize(32, 0);
    vec![
        (b"cmap", cmap),
        (b"head", head()),
        (b"hhea", hhea()),
        (b"hmtx", words(&[1_000, 0]).repeat(usize::from(GLYPHS))),
        (b"name", words(&[0, 0, 6])),
        (b"post", post),
    ]
}

fn write_ttf(path: &Path) {
    let mut rng = Rng::new(29);
    let mut glyf = Vec::new();
    let mut loca = longs(&[0]);
    for _ in 0..GLYPHS {
        glyf.extend(words(&[1, 0, 0, 1_000, 1_000, POINTS - 1, 0]));
        glyf.resize(glyf.len() + usize::from(POINTS), 1);
        for _ in 0..2 {
            let mut previous = 0;
            for _ in 0..POINTS {
                let next = rng.below(1_000) as u16;
                glyf.extend(next.wrapping_sub(previous).to_be_bytes());
                previous = next;
            }
        }
        glyf.resize(glyf.len().next_multiple_of(4), 0);
        loca.extend(longs(&[glyf.len() as u32]));
    }
    let mut maxp = longs(&[0x0001_0000]);
    maxp.extend(words(&[GLYPHS, POINTS, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]));
    let mut tables = shared_tables();
    tables.extend([(b"glyf", glyf), (b"loca", loca), (b"maxp", maxp)]);
    write_sfnt(path, 0x0001_0000, tables);
}

fn cff_number(out: &mut Vec<u8>, value: u32) {
    out.push(29);
    out.extend(value.to_be_bytes());
}

fn cff() -> Vec<u8> {
    let mut rng = Rng::new(31);
    let mut offsets = words(&[1]);
    let mut strings = Vec::new();
    for _ in 0..GLYPHS {
        strings.extend([139, 139, 21]);
        for _ in 0..POINTS * 2 {
            strings.push(39 + rng.below(200) as u8);
        }
        strings.extend([5, 14]);
        offsets.extend(words(&[strings.len() as u16 + 1]));
    }
    let mut charstrings = words(&[GLYPHS]);
    charstrings.push(2);
    charstrings.extend(offsets);
    charstrings.extend(strings);

    let mut out = vec![1, 0, 4, 1, 0, 1, 1, 1, 6];
    out.extend(b"Bench");
    out.extend([0, 1, 1, 1, 18]);
    let start = out.len() + 17 + 4;
    cff_number(&mut out, start as u32);
    out.push(17);
    cff_number(&mut out, 0);
    cff_number(&mut out, (start + charstrings.len()) as u32);
    out.push(18);
    out.extend([0; 4]);
    out.extend(charstrings);
    out
}

fn write_otf(path: &Path) {
    let mut maxp = longs(&[0x0000_5000]);
    maxp.extend(words(&[GLYPHS]));
    let mut tables = shared_tables();
    tables.extend([(b"CFF ", cff()), (b"maxp", maxp)]);
    write_sfnt(path, u32::from_be_bytes(*b"OTTO"), tables);
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn write_sfnt(path: &Path, flavor: u32, mut tables: Vec<Table>) {
    tables.sort_by_key(|(tag, _)| **tag);
    let count = tables.len() as u16;
    let selector = count.ilog2() as u16;
    let range = 16 << selector;
    let mut out = longs(&[flavor]);
    out.extend(words(&[count, range, selector, count * 16 - range]));
    let mut offset = 12 + 16 * tables.len();
    let mut head_at = 0;
    for (tag, data) in &tables {
        out.extend(*tag);
        out.extend(longs(&[checksum(data), offset as u32, data.len() as u32]));
        if *tag == b"head" {
            head_at = offset;
        }
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let adjustment = CHECKSUM_MAGIC.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adjustment.to_be_bytes());
    std::fs::write(path, out).expect("write font");
}
