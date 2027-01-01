use std::borrow::Cow;

pub(crate) const MAX_TEXT_BYTES: usize = 1024 * 1024;
const KEYWORDS: [&[u8]; 2] = [b"Raw profile type exif\0", b"Raw profile type APP1\0"];
pub(crate) const KEYWORD_BYTES: usize = 22;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

#[cfg(test)]
thread_local! {
    pub(crate) static INFLATE_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static INFLATE_PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn has_keyword(head: &[u8]) -> bool {
    KEYWORDS.iter().any(|keyword| head.starts_with(keyword))
}

pub(crate) fn payload(kind: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let rest = data.get(KEYWORD_BYTES..)?;
    let text = match kind {
        b"tEXt" => Cow::Borrowed(rest),
        b"zTXt" => match rest.split_first()? {
            (0, compressed) => Cow::Owned(inflate(compressed.get(2..)?)?),
            _ => return None,
        },
        _ => {
            let (head, fields) = rest.split_first_chunk::<2>()?;
            let [flag, method] = *head;
            let mut parts = fields.splitn(3, |&b| b == 0);
            parts.next()?;
            parts.next()?;
            let text = parts.next()?;
            match (flag, method) {
                (0, _) => Cow::Borrowed(text),
                (1, 0) => Cow::Owned(inflate(text.get(2..)?)?),
                _ => return None,
            }
        }
    };
    hex_payload(&text)
}

fn hex_payload(text: &[u8]) -> Option<Vec<u8>> {
    let mut tokens = text
        .split(|b| b.is_ascii_whitespace())
        .filter(|token| !token.is_empty());
    tokens.next()?;
    let declared: usize = std::str::from_utf8(tokens.next()?).ok()?.parse().ok()?;
    let digits: Vec<u8> = tokens.flatten().copied().collect();
    if digits.len() != declared.checked_mul(2)? {
        return None;
    }
    let nibble = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| Some(nibble(pair[0])? << 4 | nibble(pair[1])?))
        .collect()
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    hold: u32,
    held: u32,
}

impl Bits<'_> {
    fn take(&mut self, count: u32) -> Option<u32> {
        while self.held < count {
            self.hold |= u32::from(*self.data.get(self.at)?) << self.held;
            self.at += 1;
            self.held += 8;
        }
        let value = self.hold & ((1 << count) - 1);
        self.hold >>= count;
        self.held -= count;
        Some(value)
    }
}

const MAX_CODE_LENGTHS: usize = 288 + 32;

struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut count = [0u16; 16];
        for &length in lengths {
            count[usize::from(length)] += 1;
        }
        let mut left = 1i32;
        for &c in &count[1..] {
            left = (left << 1) - i32::from(c);
            if left < 0 {
                return None;
            }
        }
        let mut offset = [0u16; 16];
        for length in 1..15 {
            offset[length + 1] = offset[length] + count[length];
        }
        let mut symbol = vec![0u16; lengths.len().min(MAX_CODE_LENGTHS)];
        for (sym, &length) in lengths.iter().enumerate() {
            if length != 0 {
                symbol[usize::from(offset[usize::from(length)])] = sym as u16;
                offset[usize::from(length)] += 1;
            }
        }
        Some(Self { count, symbol })
    }

    fn decode(&self, bits: &mut Bits) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..16 {
            code |= bits.take(1)? as i32;
            let count = i32::from(self.count[length]);
            if code - count < first {
                return self.symbol.get((index + code - first) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

fn inflate(zlib: &[u8]) -> Option<Vec<u8>> {
    #[cfg(test)]
    INFLATE_CALLS.with(|calls| calls.set(calls.get() + 1));
    let mut bits = Bits {
        data: zlib,
        at: 0,
        hold: 0,
        held: 0,
    };
    let mut out = Vec::new();
    loop {
        let last = bits.take(1)?;
        match bits.take(2)? {
            0 => {
                bits.hold = 0;
                bits.held = 0;
                let header = bits.data.get(bits.at..bits.at + 4)?;
                let length = usize::from(u16::from_le_bytes([header[0], header[1]]));
                if header[2..] != [!header[0], !header[1]] {
                    return None;
                }
                let stored = bits.data.get(bits.at + 4..bits.at + 4 + length)?;
                out.extend_from_slice(stored);
                bits.at += 4 + length;
                if out.len() > MAX_TEXT_BYTES {
                    return None;
                }
            }
            1 => {
                let mut lengths = [8u8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                let literals = Huffman::new(&lengths)?;
                let distances = Huffman::new(&[5u8; 30])?;
                codes(&mut bits, &mut out, &literals, &distances)?;
            }
            2 => {
                let (literals, distances) = dynamic_tables(&mut bits)?;
                codes(&mut bits, &mut out, &literals, &distances)?;
            }
            _ => return None,
        }
        if last == 1 {
            return Some(out);
        }
    }
}

fn dynamic_tables(bits: &mut Bits) -> Option<(Huffman, Huffman)> {
    let literal_count = bits.take(5)? as usize + 257;
    let distance_count = bits.take(5)? as usize + 1;
    let code_count = bits.take(4)? as usize + 4;
    let mut code_lengths = [0u8; 19];
    for &slot in &CODE_LENGTH_ORDER[..code_count] {
        code_lengths[slot] = bits.take(3)? as u8;
    }
    let code = Huffman::new(&code_lengths)?;
    let mut lengths = vec![0u8; (literal_count + distance_count).min(MAX_CODE_LENGTHS)];
    let mut filled = 0;
    while filled < lengths.len() {
        let sym = code.decode(bits)?;
        let (value, repeat) = match sym {
            0..=15 => (sym as u8, 1),
            16 => (
                *lengths.get(filled.checked_sub(1)?)?,
                3 + bits.take(2)? as usize,
            ),
            17 => (0, 3 + bits.take(3)? as usize),
            _ => (0, 11 + bits.take(7)? as usize),
        };
        lengths.get_mut(filled..filled + repeat)?.fill(value);
        filled += repeat;
    }
    Some((
        Huffman::new(&lengths[..literal_count])?,
        Huffman::new(&lengths[literal_count..])?,
    ))
}

fn codes(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    literals: &Huffman,
    distances: &Huffman,
) -> Option<()> {
    loop {
        let sym = usize::from(literals.decode(bits)?);
        match sym {
            0..=255 => out.push(sym as u8),
            256 => return Some(()),
            _ => {
                let slot = sym - 257;
                let length = usize::from(*LENGTH_BASE.get(slot)?)
                    + bits.take(u32::from(LENGTH_EXTRA[slot]))? as usize;
                let slot = usize::from(distances.decode(bits)?);
                let distance = usize::from(*DISTANCE_BASE.get(slot)?)
                    + bits.take(u32::from(DISTANCE_EXTRA[slot]))? as usize;
                let from = out.len().checked_sub(distance)?;
                for i in 0..length {
                    out.push(out[from + i]);
                }
            }
        }
        #[cfg(test)]
        INFLATE_PEAK.with(|peak| peak.set(peak.get().max(out.len())));
        if out.len() > MAX_TEXT_BYTES {
            return None;
        }
    }
}
