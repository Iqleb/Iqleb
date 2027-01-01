use std::path::PathBuf;

use super::raw::crc32;

pub const FILETIME_SECONDS: i64 = 1_600_000_000;
pub const FILETIME_NANOS: u32 = 123_456_700;

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("archives")
        .join("sevenz")
        .join(name)
}

pub fn readme() -> Vec<u8> {
    b"hello 7z line\n".repeat(600)
}

pub fn blob() -> Vec<u8> {
    let mut state = 0x1234_5678_u32;
    (0..2000)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

pub fn program() -> Vec<u8> {
    (0..800_u32)
        .flat_map(|i| [0xe8, (i * 7) as u8, (i >> 1) as u8, 0, 0])
        .collect()
}

pub fn series() -> Vec<u8> {
    (0..500_u32)
        .flat_map(|i| (i * 1000).to_le_bytes())
        .collect()
}

pub fn unicode() -> Vec<u8> {
    b"unicode name\n".to_vec()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    File(Vec<u8>),
    Directory,
    Link(&'static str),
}

pub fn expected() -> Vec<(&'static str, Expect)> {
    vec![
        ("bin", Expect::Directory),
        ("bin/blob.bin", Expect::File(blob())),
        ("bin/prog.exe", Expect::File(program())),
        ("bin/series.dat", Expect::File(series())),
        ("docs", Expect::Directory),
        ("docs/empty.txt", Expect::File(Vec::new())),
        ("docs/readme.txt", Expect::File(readme())),
        ("empty-dir", Expect::Directory),
        ("link", Expect::Link("docs/readme.txt")),
        ("\u{fc}n\u{ef}", Expect::Directory),
        (
            "\u{fc}n\u{ef}/\u{65e5}\u{672c}.txt",
            Expect::File(unicode()),
        ),
    ]
}

pub const FIXTURES: [(&str, &str); 9] = [
    ("solid.7z", "lzma2"),
    ("nonsolid.7z", "lzma2"),
    ("lzma1.7z", "lzma"),
    ("bcj.7z", "lzma2"),
    ("delta.7z", "lzma2"),
    ("bzip2.7z", "bzip2"),
    ("deflate.7z", "deflate"),
    ("copy.7z", "copy"),
    ("plain-header.7z", "lzma2"),
];

pub fn number(out: &mut Vec<u8>, value: u64) {
    let mut first = 0_u8;
    let mut mask = 0x80_u8;
    let mut extra = 0;
    while extra < 8 {
        if value < 1_u64 << (7 * (extra + 1)) {
            first |= (value >> (8 * extra)) as u8;
            break;
        }
        first |= mask;
        mask >>= 1;
        extra += 1;
    }
    out.push(first);
    out.extend_from_slice(&value.to_le_bytes()[..extra]);
}

fn flags(out: &mut Vec<u8>, id: u8, set: &[bool]) {
    let mut bits = vec![0_u8; set.len().div_ceil(8)];
    for (i, set) in set.iter().enumerate() {
        bits[i / 8] |= u8::from(*set) << (7 - i % 8);
    }
    out.push(id);
    number(out, bits.len() as u64);
    out.extend_from_slice(&bits);
}

pub fn seal(packed: &[u8], header: &[u8]) -> Vec<u8> {
    let mut start = Vec::new();
    start.extend_from_slice(&(packed.len() as u64).to_le_bytes());
    start.extend_from_slice(&(header.len() as u64).to_le_bytes());
    start.extend_from_slice(&crc32(header).to_le_bytes());
    let mut out = vec![b'7', b'z', 0xbc, 0xaf, 0x27, 0x1c, 0, 4];
    out.extend_from_slice(&crc32(&start).to_le_bytes());
    out.extend_from_slice(&start);
    out.extend_from_slice(packed);
    out.extend_from_slice(header);
    out
}

pub struct Layout {
    pub coders: Vec<(Vec<u8>, Vec<u8>)>,
    pub packed: Vec<u8>,
    pub unpack: u64,
    pub sizes: Vec<u64>,
    pub names: Vec<String>,
    pub empty_streams: Vec<bool>,
    pub anti: Vec<bool>,
}

impl Layout {
    pub fn one_file(id: &[u8], props: &[u8], packed: Vec<u8>, unpack: u64) -> Self {
        Self {
            coders: vec![(id.to_vec(), props.to_vec())],
            packed,
            unpack,
            sizes: vec![unpack],
            names: vec!["a.txt".to_string()],
            empty_streams: vec![false],
            anti: Vec::new(),
        }
    }

    pub fn build(&self) -> Vec<u8> {
        seal(&self.packed, &self.header())
    }

    pub fn header(&self) -> Vec<u8> {
        let mut out = vec![0x01];
        if !self.sizes.is_empty() {
            out.push(0x04);
            out.push(0x06);
            number(&mut out, 0);
            number(&mut out, 1);
            out.push(0x09);
            number(&mut out, self.packed.len() as u64);
            out.push(0x00);
            out.push(0x07);
            out.push(0x0b);
            number(&mut out, 1);
            out.push(0);
            number(&mut out, self.coders.len() as u64);
            for (id, props) in &self.coders {
                let flags = id.len() as u8 | if props.is_empty() { 0 } else { 0x20 };
                out.push(flags);
                out.extend_from_slice(id);
                if !props.is_empty() {
                    number(&mut out, props.len() as u64);
                    out.extend_from_slice(props);
                }
            }
            for pair in 0..self.coders.len().saturating_sub(1) {
                number(&mut out, pair as u64);
                number(&mut out, pair as u64 + 1);
            }
            out.push(0x0c);
            for _ in &self.coders {
                number(&mut out, self.unpack);
            }
            out.push(0x00);
            out.push(0x08);
            out.push(0x0d);
            number(&mut out, self.sizes.len() as u64);
            if self.sizes.len() > 1 {
                out.push(0x09);
                for size in &self.sizes[..self.sizes.len() - 1] {
                    number(&mut out, *size);
                }
            }
            out.push(0x00);
            out.push(0x00);
        }
        out.push(0x05);
        number(&mut out, self.names.len() as u64);
        if self.empty_streams.iter().any(|set| *set) {
            flags(&mut out, 0x0e, &self.empty_streams);
        }
        if self.anti.iter().any(|set| *set) {
            flags(&mut out, 0x10, &self.anti);
        }
        let mut names = vec![0_u8];
        for name in &self.names {
            for unit in name.encode_utf16() {
                names.extend_from_slice(&unit.to_le_bytes());
            }
            names.extend_from_slice(&[0, 0]);
        }
        out.push(0x11);
        number(&mut out, names.len() as u64);
        out.extend_from_slice(&names);
        out.push(0x00);
        out.push(0x00);
        out
    }
}

pub fn lzma_props(dictionary: u32) -> Vec<u8> {
    let mut props = vec![0x5d];
    props.extend_from_slice(&dictionary.to_le_bytes());
    props
}
