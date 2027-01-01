struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
    count: u32,
}

impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<u32> {
        while self.count < n {
            self.bit |= u32::from(*self.data.get(self.pos)?) << self.count;
            self.pos += 1;
            self.count += 8;
        }
        let value = self.bit & ((1u32 << n) - 1);
        self.bit >>= n;
        self.count -= n;
        Some(value)
    }
}

struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

fn huffman(lengths: &[u8]) -> Huffman {
    let mut counts = [0u16; 16];
    for length in lengths {
        counts[usize::from(*length)] += 1;
    }
    counts[0] = 0;
    let mut offsets = [0u16; 16];
    for length in 1..15 {
        offsets[length + 1] = offsets[length] + counts[length];
    }
    let mut symbols = vec![0u16; lengths.len()];
    for (symbol, length) in lengths.iter().enumerate() {
        if *length != 0 {
            symbols[usize::from(offsets[usize::from(*length)])] = symbol as u16;
            offsets[usize::from(*length)] += 1;
        }
    }
    Huffman { counts, symbols }
}

fn decode(bits: &mut Bits, table: &Huffman) -> Option<usize> {
    let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
    for length in 1..16 {
        code |= bits.take(1)? as i32;
        let count = i32::from(table.counts[length]);
        if code - count < first {
            return table
                .symbols
                .get((index + code - first) as usize)
                .map(|symbol| usize::from(*symbol));
        }
        index += count;
        first = (first + count) << 1;
        code <<= 1;
    }
    None
}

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

fn dynamic_tables(bits: &mut Bits) -> Option<(Huffman, Huffman)> {
    let literals = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let header = bits.take(4)? as usize + 4;
    let mut lengths = [0u8; 320];
    for index in 0..header {
        lengths[CODE_LENGTH_ORDER[index]] = bits.take(3)? as u8;
    }
    let code_lengths = huffman(&lengths[..19]);
    lengths = [0u8; 320];
    let mut index = 0;
    while index < literals + distances {
        let symbol = decode(bits, &code_lengths)?;
        let (value, repeat) = match symbol {
            0..=15 => (symbol as u8, 1),
            16 => (
                *lengths.get(index.checked_sub(1)?)?,
                3 + bits.take(2)? as usize,
            ),
            17 => (0, 3 + bits.take(3)? as usize),
            _ => (0, 11 + bits.take(7)? as usize),
        };
        if index + repeat > literals + distances {
            return None;
        }
        lengths[index..index + repeat].fill(value);
        index += repeat;
    }
    Some((
        huffman(&lengths[..literals]),
        huffman(&lengths[literals..literals + distances]),
    ))
}

fn inflate_block(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    literals: &Huffman,
    distances: &Huffman,
) -> Option<()> {
    loop {
        let symbol = decode(bits, literals)?;
        if symbol < 256 {
            out.push(symbol as u8);
            continue;
        }
        if symbol == 256 {
            return Some(());
        }
        let symbol = symbol - 257;
        let length = usize::from(*LENGTH_BASE.get(symbol)?)
            + bits.take(u32::from(LENGTH_EXTRA[symbol]))? as usize;
        let slot = decode(bits, distances)?;
        let distance = usize::from(*DISTANCE_BASE.get(slot)?)
            + bits.take(u32::from(DISTANCE_EXTRA[slot]))? as usize;
        copy_back(out, distance, length)?;
    }
}

fn copy_back(out: &mut Vec<u8>, distance: usize, length: usize) -> Option<()> {
    if distance == 0 || distance > out.len() {
        return None;
    }
    for _ in 0..length {
        out.push(out[out.len() - distance]);
    }
    Some(())
}

fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    let mut bits = Bits {
        data,
        pos: 0,
        bit: 0,
        count: 0,
    };
    let mut out = Vec::new();
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => {
                bits.bit = 0;
                bits.count = 0;
                let len =
                    usize::from(*data.get(bits.pos)?) | usize::from(*data.get(bits.pos + 1)?) << 8;
                out.extend_from_slice(data.get(bits.pos + 4..bits.pos + 4 + len)?);
                bits.pos += 4 + len;
            }
            1 => {
                let mut lengths = [8u8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                inflate_block(
                    &mut bits,
                    &mut out,
                    &huffman(&lengths),
                    &huffman(&[5u8; 30]),
                )?;
            }
            2 => {
                let (literals, distances) = dynamic_tables(&mut bits)?;
                inflate_block(&mut bits, &mut out, &literals, &distances)?;
            }
            _ => return None,
        }
        if last {
            return Some(out);
        }
    }
}

pub(super) fn varint(data: &[u8], at: &mut usize) -> Option<usize> {
    let mut value = 0usize;
    for shift in (0..35).step_by(7) {
        let byte = *data.get(*at)?;
        *at += 1;
        value |= usize::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn snappy(data: &[u8]) -> Option<Vec<u8>> {
    let mut at = 0;
    let total = varint(data, &mut at)?;
    let mut out = Vec::new();
    while out.len() < total {
        let tag = *data.get(at)?;
        at += 1;
        if tag & 3 == 0 {
            let mut length = usize::from(tag >> 2);
            if length >= 60 {
                let extra = length - 59;
                length = data
                    .get(at..at + extra)?
                    .iter()
                    .rev()
                    .fold(0, |sum, byte| (sum << 8) | usize::from(*byte));
                at += extra;
            }
            out.extend_from_slice(data.get(at..at + length + 1)?);
            at += length + 1;
            continue;
        }
        let (length, width) = match tag & 3 {
            1 => (4 + usize::from((tag >> 2) & 7), 1),
            2 => (1 + usize::from(tag >> 2), 2),
            _ => (1 + usize::from(tag >> 2), 4),
        };
        let mut distance = data
            .get(at..at + width)?
            .iter()
            .rev()
            .fold(0, |sum, byte| (sum << 8) | usize::from(*byte));
        at += width;
        if tag & 3 == 1 {
            distance |= usize::from(tag >> 5) << 8;
        }
        copy_back(&mut out, distance, length)?;
    }
    Some(out)
}

fn lz4(data: &[u8]) -> Option<Vec<u8>> {
    let mut at = 0;
    let mut out = Vec::new();
    let extended = |at: &mut usize, mut length: usize| -> Option<usize> {
        if length == 15 {
            loop {
                let byte = *data.get(*at)?;
                *at += 1;
                length += usize::from(byte);
                if byte != 255 {
                    break;
                }
            }
        }
        Some(length)
    };
    while at < data.len() {
        let token = data[at];
        at += 1;
        let literals = extended(&mut at, usize::from(token >> 4))?;
        out.extend_from_slice(data.get(at..at + literals)?);
        at += literals;
        if at == data.len() {
            break;
        }
        let distance = usize::from(*data.get(at)?) | usize::from(*data.get(at + 1)?) << 8;
        at += 2;
        let length = extended(&mut at, usize::from(token & 15))? + 4;
        copy_back(&mut out, distance, length)?;
    }
    Some(out)
}

pub(super) fn chunk_bodies(
    data: &[u8],
    start: usize,
    end: usize,
) -> Option<Vec<(usize, usize, bool)>> {
    let mut found = Vec::new();
    let mut at = start;
    while at + 3 <= end {
        let header = usize::from(data[at])
            | usize::from(data[at + 1]) << 8
            | usize::from(data[at + 2]) << 16;
        let length = header >> 1;
        if at + 3 + length > end {
            return None;
        }
        found.push((at + 3, at + 3 + length, header & 1 == 1));
        at += 3 + length;
    }
    Some(found)
}

pub(super) struct Decoded {
    pub(super) bytes: Vec<u8>,
    pub(super) stored: Vec<(usize, usize, usize)>,
}

impl Decoded {
    pub(super) fn file_range(&self, from: usize, len: usize) -> Option<usize> {
        self.stored.iter().find_map(|(file, decoded, size)| {
            (from >= *decoded && from + len <= decoded + size).then(|| file + from - decoded)
        })
    }
}

pub(super) fn decompress(kind: usize, data: &[u8], start: usize, end: usize) -> Option<Decoded> {
    if kind == 0 {
        return Some(Decoded {
            bytes: data.get(start..end)?.to_vec(),
            stored: vec![(start, 0, end - start)],
        });
    }
    let mut out = Decoded {
        bytes: Vec::new(),
        stored: Vec::new(),
    };
    for (from, to, original) in chunk_bodies(data, start, end)? {
        let body = &data[from..to];
        match (original, kind) {
            (true, _) => {
                out.stored.push((from, out.bytes.len(), body.len()));
                out.bytes.extend_from_slice(body);
            }
            (false, 1) => out.bytes.extend(inflate(body)?),
            (false, 2) => out.bytes.extend(snappy(body)?),
            (false, 4) => out.bytes.extend(lz4(body)?),
            (false, 5) => out.bytes.extend(zstd::stream::decode_all(body).ok()?),
            _ => return None,
        }
    }
    Some(out)
}
