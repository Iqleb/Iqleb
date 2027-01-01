use std::io::{self, BufReader, Read, Seek, SeekFrom};

use crate::jpeg_segments::{walk, Marker};

const MAX_COMPONENTS: usize = 4;
const MAX_SYMBOL: u8 = 16;

fn damaged(message: &'static str) -> io::Error {
    crate::own_io(io::ErrorKind::InvalidData, message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Frame {
    pub(super) precision: u8,
    pub(super) components: u8,
    pub(super) width: u32,
    pub(super) height: u32,
}

impl Frame {
    pub(super) fn bytes_per_sample(self) -> u64 {
        if self.precision > 8 {
            2
        } else {
            1
        }
    }

    pub(super) fn bytes(self) -> u64 {
        u64::from(self.width)
            * u64::from(self.height)
            * u64::from(self.components)
            * self.bytes_per_sample()
    }
}

#[derive(Clone, Default)]
struct Table {
    first_code: [i32; 18],
    last_code: [i32; 18],
    first_index: [usize; 18],
    symbols: Vec<u8>,
}

struct Parsed<'a> {
    frame: Frame,
    tables: [Option<Table>; 4],
    selectors: Vec<usize>,
    restart: usize,
    predictor: u8,
    shift: u8,
    entropy: &'a [u8],
}

#[derive(Default)]
struct State {
    tables: [Option<Table>; 4],
    restart: usize,
}

fn segment<'a>(data: &'a [u8], at: &mut usize) -> io::Result<&'a [u8]> {
    let length = data
        .get(*at..*at + 2)
        .map(|bytes| usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
        .filter(|length| *length >= 2)
        .ok_or_else(|| damaged("lossless JPEG segment is cut short"))?;
    let body = data
        .get(*at + 2..*at + length)
        .ok_or_else(|| damaged("lossless JPEG segment is cut short"))?;
    *at += length;
    Ok(body)
}

fn read_table(body: &[u8], state: &mut State) -> io::Result<()> {
    let mut rest = body;
    while !rest.is_empty() {
        let head = *rest.first().ok_or_else(|| damaged("empty Huffman table"))?;
        let counts = rest
            .get(1..17)
            .ok_or_else(|| damaged("Huffman table is cut short"))?;
        let total: usize = counts.iter().map(|count| usize::from(*count)).sum();
        if total > usize::from(MAX_SYMBOL) + 1 {
            return Err(damaged("lossless JPEG Huffman table has too many symbols"));
        }
        let symbols = rest
            .get(17..17 + total)
            .ok_or_else(|| damaged("Huffman table is cut short"))?;
        if symbols.iter().any(|symbol| *symbol > MAX_SYMBOL) {
            return Err(damaged("lossless JPEG difference category is out of range"));
        }
        rest = &rest[17 + total..];
        if head >> 4 != 0 || head & 15 > 3 {
            continue;
        }
        let mut table = Table {
            symbols: symbols.to_vec(),
            ..Table::default()
        };
        let mut code = 0i32;
        let mut index = 0usize;
        for length in 1..=16usize {
            let count = i32::from(counts[length - 1]);
            table.first_index[length] = index;
            table.first_code[length] = code;
            code += count;
            if code > 1 << length {
                return Err(damaged("lossless JPEG Huffman table is oversubscribed"));
            }
            table.last_code[length] = if count == 0 { -1 } else { code - 1 };
            index += count as usize;
            code <<= 1;
        }
        state.tables[usize::from(head & 15)] = Some(table);
    }
    Ok(())
}

fn read_frame(body: &[u8]) -> io::Result<Frame> {
    let head = body
        .get(..6)
        .ok_or_else(|| damaged("lossless JPEG frame header is cut short"))?;
    let precision = head[0];
    let height = u32::from(u16::from_be_bytes([head[1], head[2]]));
    let width = u32::from(u16::from_be_bytes([head[3], head[4]]));
    let components = head[5];
    if !(2..=16).contains(&precision) {
        return Err(damaged("lossless JPEG sample precision is out of range"));
    }
    if width == 0 || height == 0 {
        return Err(damaged("lossless JPEG frame has no pixels"));
    }
    if components == 0 || usize::from(components) > MAX_COMPONENTS {
        return Err(damaged("lossless JPEG component count is out of range"));
    }
    let listed = body
        .get(6..6 + 3 * usize::from(components))
        .ok_or_else(|| damaged("lossless JPEG frame header is cut short"))?;
    if listed.chunks(3).any(|component| component[1] != 0x11) {
        return Err(damaged("lossless JPEG with subsampled components"));
    }
    Ok(Frame {
        precision,
        components,
        width,
        height,
    })
}

fn parse<'a>(tables: &'a [u8], data: &'a [u8]) -> io::Result<Parsed<'a>> {
    let mut state = State::default();
    let mut frame = None;
    let mut ids: Vec<u8> = Vec::new();
    for (stream, last) in [(tables, false), (data, true)] {
        if stream.is_empty() {
            continue;
        }
        if stream.get(..2) != Some(&[0xFF, 0xD8]) {
            return Err(damaged("lossless JPEG stream does not start with SOI"));
        }
        let mut at = 2;
        loop {
            while stream.get(at) == Some(&0xFF) && stream.get(at + 1) == Some(&0xFF) {
                at += 1;
            }
            let marker = match (stream.get(at), stream.get(at + 1)) {
                (Some(0xFF), Some(marker)) => *marker,
                (None, _) if !last => break,
                _ => return Err(damaged("lossless JPEG stream is cut short")),
            };
            at += 2;
            match marker {
                0xD8 | 0x01 | 0xD0..=0xD7 => {}
                0xD9 if !last => break,
                0xD9 => return Err(damaged("lossless JPEG stream ends before its scan")),
                0xC4 => read_table(segment(stream, &mut at)?, &mut state)?,
                0xDD => {
                    let body = segment(stream, &mut at)?;
                    let value = body
                        .get(..2)
                        .ok_or_else(|| damaged("restart interval is cut short"))?;
                    state.restart = usize::from(u16::from_be_bytes([value[0], value[1]]));
                }
                0xC3 => {
                    if frame.is_some() {
                        return Err(damaged("lossless JPEG has two frame headers"));
                    }
                    let body = segment(stream, &mut at)?;
                    frame = Some(read_frame(body)?);
                    ids = body[6..].chunks(3).map(|component| component[0]).collect();
                }
                0xC0..=0xCF if !matches!(marker, 0xC8 | 0xCC) => {
                    return Err(damaged("a frame that is not lossless Huffman"));
                }
                0xDA => {
                    let frame = frame.ok_or_else(|| damaged("scan comes before its frame"))?;
                    let body = segment(stream, &mut at)?;
                    return scan(frame, &ids, body, &stream[at..], state);
                }
                _ => {
                    segment(stream, &mut at)?;
                }
            }
        }
    }
    Err(damaged("lossless JPEG stream has no scan"))
}

fn scan<'a>(
    frame: Frame,
    ids: &[u8],
    body: &[u8],
    entropy: &'a [u8],
    state: State,
) -> io::Result<Parsed<'a>> {
    let count = usize::from(
        *body
            .first()
            .ok_or_else(|| damaged("scan header is cut short"))?,
    );
    if count != usize::from(frame.components) {
        return Err(damaged("a lossless JPEG scan must carry every component"));
    }
    let listed = body
        .get(1..1 + 2 * count)
        .ok_or_else(|| damaged("scan header is cut short"))?;
    let tail = body
        .get(1 + 2 * count..4 + 2 * count)
        .ok_or_else(|| damaged("scan header is cut short"))?;
    let mut selectors = Vec::new();
    for (position, entry) in listed.chunks(2).enumerate() {
        if entry[0] != ids[position] {
            return Err(damaged("scan lists components out of frame order"));
        }
        let selector = usize::from(entry[1] >> 4);
        if selector > 3 || state.tables[selector].is_none() {
            return Err(damaged("scan names a Huffman table that was not defined"));
        }
        selectors.push(selector);
    }
    let predictor = tail[0];
    let shift = tail[2] & 15;
    if !(1..=7).contains(&predictor) {
        return Err(damaged("lossless JPEG predictor is out of range"));
    }
    if shift >= frame.precision {
        return Err(damaged("lossless JPEG point transform is out of range"));
    }
    Ok(Parsed {
        frame,
        tables: state.tables,
        selectors,
        restart: state.restart,
        predictor,
        shift,
        entropy,
    })
}

pub(super) fn header_of(
    source: &mut (impl Read + Seek),
    start: u64,
    count: u64,
) -> io::Result<Option<(Frame, bool)>> {
    source.seek(SeekFrom::Start(start))?;
    let mut frame = None;
    let mut transformed = false;
    let mut reader = BufReader::with_capacity(4096, source.take(count));
    let result = walk(&mut reader, |marker, body| {
        match marker {
            Marker::StartOfFrame(0xC3) if frame.is_none() => {
                frame = read_frame(body).ok();
                return frame.is_some();
            }
            Marker::StartOfFrame(_) => return false,
            Marker::App(0) => transformed |= body.len() >= 14 && body.starts_with(b"JFIF\0"),
            Marker::App(14) if body.starts_with(b"Adobe") => {
                transformed |= body.get(11).is_some_and(|transform| *transform != 0)
            }
            _ => {}
        }
        true
    });
    if let Err(error) = result {
        if !matches!(
            error.kind(),
            io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData
        ) {
            return Err(error);
        }
    }
    Ok(frame.map(|frame| (frame, !transformed)))
}

pub(super) fn peek(tables: &[u8], data: &[u8]) -> io::Result<Frame> {
    parse(tables, data).map(|parsed| parsed.frame)
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    held: u32,
    count: u32,
}

impl Bits<'_> {
    fn bit(&mut self) -> io::Result<u32> {
        if self.count == 0 {
            let byte = *self
                .data
                .get(self.at)
                .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
            self.at += 1;
            if byte == 0xFF {
                match self.data.get(self.at) {
                    Some(0) => self.at += 1,
                    Some(_) => return Err(damaged("lossless JPEG entropy data ends early")),
                    None => return Err(io::ErrorKind::UnexpectedEof.into()),
                }
            }
            self.held = u32::from(byte);
            self.count = 8;
        }
        self.count -= 1;
        Ok((self.held >> self.count) & 1)
    }

    fn many(&mut self, count: u32) -> io::Result<i32> {
        let mut value = 0i32;
        for _ in 0..count {
            value = value << 1 | self.bit()? as i32;
        }
        Ok(value)
    }

    fn restart(&mut self, number: usize) -> io::Result<()> {
        self.count = 0;
        let expected = 0xD0 + (number % 8) as u8;
        if self.data.get(self.at..self.at + 2) != Some(&[0xFF, expected]) {
            return Err(damaged("lossless JPEG restart marker is missing"));
        }
        self.at += 2;
        Ok(())
    }

    fn symbol(&mut self, table: &Table) -> io::Result<u8> {
        let mut code = 0i32;
        for length in 1..=16usize {
            code = code << 1 | self.bit()? as i32;
            if table.last_code[length] >= 0 && code <= table.last_code[length] {
                let index = table.first_index[length] + (code - table.first_code[length]) as usize;
                return table
                    .symbols
                    .get(index)
                    .copied()
                    .ok_or_else(|| damaged("lossless JPEG Huffman code is invalid"));
            }
        }
        Err(damaged("lossless JPEG Huffman code is invalid"))
    }

    fn difference(&mut self, table: &Table) -> io::Result<i32> {
        let category = u32::from(self.symbol(table)?);
        match category {
            0 => Ok(0),
            16 => Ok(32768),
            _ => {
                let value = self.many(category)?;
                Ok(if value < 1 << (category - 1) {
                    value - (1 << category) + 1
                } else {
                    value
                })
            }
        }
    }
}

fn predicted(predictor: u8, left: i32, above: i32, corner: i32) -> i32 {
    match predictor {
        1 => left,
        2 => above,
        3 => corner,
        4 => left + above - corner,
        5 => left + ((above - corner) >> 1),
        6 => above + ((left - corner) >> 1),
        _ => (left + above) >> 1,
    }
}

fn stored(target: &[u8], sample: usize, wide: bool, little_endian: bool, shift: u8) -> i32 {
    let value = if wide {
        let pair = [target[sample * 2], target[sample * 2 + 1]];
        if little_endian {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    } else {
        u16::from(target[sample])
    };
    i32::from(value >> shift)
}

pub(super) fn decode(
    tables: &[u8],
    data: &[u8],
    expected: (u64, u64),
    little_endian: bool,
    target: &mut [u8],
) -> io::Result<Frame> {
    let parsed = parse(tables, data)?;
    let frame = parsed.frame;
    if (u64::from(frame.width), u64::from(frame.height)) != expected {
        return Err(damaged(
            "lossless JPEG frame does not match its strip or tile",
        ));
    }
    if frame.bytes() != target.len() as u64 {
        return Err(damaged("lossless JPEG is larger than its page"));
    }
    let samples = u64::from(frame.width) * u64::from(frame.height) * u64::from(frame.components);
    if (parsed.entropy.len() as u64).saturating_mul(8) < samples {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let width = frame.width as usize;
    let n = usize::from(frame.components);
    let mut bits = Bits {
        data: parsed.entropy,
        at: 0,
        held: 0,
        count: 0,
    };
    let initial = 1i32 << (frame.precision - parsed.shift - 1);
    let wide = frame.precision > 8;
    let mut interval_start = 0usize;
    let mut intervals = 0usize;
    for index in 0..width * frame.height as usize {
        let (x, y) = (index % width, index / width);
        if parsed.restart > 0 && index > 0 && index % parsed.restart == 0 {
            bits.restart(intervals)?;
            intervals += 1;
            interval_start = index;
        }
        for component in 0..n {
            let table = parsed.tables[parsed.selectors[component]]
                .as_ref()
                .ok_or_else(|| damaged("missing Huffman table"))?;
            let difference = bits.difference(table)?;
            let sample = index * n + component;
            let read = |from: usize| stored(target, from, wide, little_endian, parsed.shift);
            let prediction = if index == interval_start {
                initial
            } else if y == interval_start / width {
                read(sample - n)
            } else if x == 0 {
                read(sample - width * n)
            } else {
                predicted(
                    parsed.predictor,
                    read(sample - n),
                    read(sample - width * n),
                    read(sample - width * n - n),
                )
            };
            let value = (prediction + difference) & 0xFFFF;
            let output = ((value as u32) << parsed.shift) & 0xFFFF;
            if wide {
                let pair = if little_endian {
                    (output as u16).to_le_bytes()
                } else {
                    (output as u16).to_be_bytes()
                };
                target[sample * 2..sample * 2 + 2].copy_from_slice(&pair);
            } else {
                target[sample] = output as u8;
            }
        }
    }
    Ok(frame)
}
