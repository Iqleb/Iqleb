use super::codecs::varint;
use super::ranges::uint;

pub(super) const FORMATS: [&str; 9] = [
    "orc", "parquet", "arrow", "dta", "xpt", "xlsx", "xlsb", "xls", "ods",
];

const EDGE: usize = 4096;
const ZIP_TAIL: usize = 66 * 1024;

pub(super) struct Prng(u64);

impl Prng {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

pub(super) fn path_hash(path: &str) -> u64 {
    path.bytes().fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

fn tail_region(len: usize, trailer: usize, body: usize) -> std::ops::Range<usize> {
    len.saturating_sub(trailer.saturating_add(body))..len
}

fn parquet_region(bytes: &[u8]) -> Option<std::ops::Range<usize>> {
    let len = bytes.len();
    if len < 12 || !bytes.ends_with(b"PAR1") {
        return None;
    }
    Some(tail_region(
        len,
        8,
        uint(bytes, len - 8, 4, false)? as usize,
    ))
}

fn arrow_region(bytes: &[u8]) -> Option<std::ops::Range<usize>> {
    let len = bytes.len();
    if len < 16 || !bytes.ends_with(b"ARROW1") {
        return None;
    }
    Some(tail_region(
        len,
        10,
        uint(bytes, len - 10, 4, false)? as usize,
    ))
}

fn orc_region(bytes: &[u8]) -> Option<std::ops::Range<usize>> {
    let len = bytes.len();
    let postscript = usize::from(*bytes.last()?);
    let start = len.checked_sub(1 + postscript)?;
    if *bytes.get(start)? != 0x08 {
        return None;
    }
    let footer = varint(bytes.get(start + 1..len - 1)?, &mut 0)?;
    Some(tail_region(len, 1 + postscript, footer))
}

fn zip_region(bytes: &[u8]) -> Option<std::ops::Range<usize>> {
    let from = bytes.len().saturating_sub(ZIP_TAIL);
    let end = bytes[from..]
        .windows(4)
        .rposition(|window| window == b"PK\x05\x06")?
        + from;
    let size = uint(bytes, end + 12, 4, false)? as usize;
    let start = uint(bytes, end + 16, 4, false)? as usize;
    Some(start..start.saturating_add(size).saturating_add(22))
}

fn structure_region(format: &str, bytes: &[u8]) -> Option<std::ops::Range<usize>> {
    match format {
        "parquet" => parquet_region(bytes),
        "arrow" => arrow_region(bytes),
        "orc" => orc_region(bytes),
        "xlsx" | "xlsb" | "ods" => zip_region(bytes),
        _ => None,
    }
}

pub(super) fn structure_offsets(format: &str, bytes: &[u8]) -> Vec<usize> {
    let len = bytes.len();
    let mut offsets: Vec<usize> = (0..EDGE.min(len))
        .chain(len.saturating_sub(EDGE)..len)
        .collect();
    if let Some(region) = structure_region(format, bytes) {
        offsets.extend(region.start.min(len)..region.end.min(len));
    }
    offsets.sort_unstable();
    offsets.dedup();
    offsets
}

pub(super) fn choose(offsets: &[usize], budget: usize, prng: &mut Prng) -> Vec<(usize, u8)> {
    let mut candidates: Vec<(usize, u8)> = offsets
        .iter()
        .flat_map(|&offset| (0..8).map(move |bit| (offset, bit)))
        .collect();
    let keep = budget.min(candidates.len());
    for index in 0..keep {
        let pick = index + prng.below(candidates.len() - index);
        candidates.swap(index, pick);
    }
    candidates.truncate(keep);
    candidates.sort_unstable();
    candidates
}
