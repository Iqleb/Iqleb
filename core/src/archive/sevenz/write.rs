use std::io::{self, SeekFrom, Write};

use flate2::Crc;
use liblzma::stream::{Filters, LzmaOptions, Stream};
use liblzma::write::XzEncoder;

use super::filetime::{filetime_range, to_filetime};
use super::header::{crc32, id, START_HEADER_BYTES};
use super::SIGNATURE;
use crate::archive::crew::{Crew, Halt};
use crate::archive::entry::{Entry, EntryKind, TimeResolution};
use crate::archive::pipeline::{EntryWriter, WriterCaps};
use crate::archive::OutputSink;
use crate::cancel::ConversionCancellation;

pub const DEFAULT_LEVEL: u32 = 5;
const MAX_LEVEL: u32 = 9;
const MIB: u64 = 1 << 20;
const DICTIONARY_BYTES: [u64; 10] = [
    256 << 10,
    MIB,
    2 * MIB,
    4 * MIB,
    4 * MIB,
    4 * MIB,
    8 * MIB,
    16 * MIB,
    32 * MIB,
    64 * MIB,
];
const ENCODER_MIB: [u64; 10] = [3, 9, 17, 32, 48, 48, 94, 186, 370, 674];
const MIN_BLOCK_BYTES: u64 = 4 * MIB;
const FEED_BYTES: usize = 64 * 1024;
const RECORD_OVERHEAD_BYTES: usize = 96;
const WORKING_BYTES: usize = 320 * 1024;
const UNIX_EXTENSION: u32 = 0x8000;
const ARCHIVE_ATTRIBUTE: u32 = 0x20;
const DIRECTORY_ATTRIBUTE: u32 = 0x10;
const LZMA2_ID: u8 = 0x21;
const LZMA2_END: u8 = 0x00;
const COPY_ID: u8 = 0x00;
const FORMAT_MINOR_VERSION: u8 = 4;

#[derive(PartialEq, Eq)]
enum Content {
    Directory,
    Empty,
    Stream,
}

struct Record {
    name: Vec<u16>,
    content: Content,
    attributes: u32,
    modified: Option<u64>,
}

struct Sub {
    size: u64,
    crc: u32,
}

struct Open {
    crc: Crc,
    size: u64,
}

enum Block {
    Held(Vec<u8>),
    Streamed(Box<XzEncoder<Vec<u8>>>, usize),
}

pub struct SevenZWriter {
    caps: WriterCaps,
    level: u32,
    records: Vec<Record>,
    subs: Vec<Sub>,
    names_bytes: usize,
    crew: Crew<Vec<u8>>,
    block: Option<Block>,
    packed: u64,
    open: Option<Open>,
}

impl Default for SevenZWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl SevenZWriter {
    pub fn new() -> Self {
        Self {
            caps: WriterCaps {
                format: "7z",
                time: TimeResolution::HundredNanos,
                time_range: filetime_range(),
                modes: true,
                owners: false,
                xattrs: false,
                symlinks: true,
                levels: Some((0, MAX_LEVEL)),
                stores: false,
                single_entry: false,
            },
            level: DEFAULT_LEVEL,
            records: Vec::new(),
            subs: Vec::new(),
            names_bytes: 0,
            crew: Crew::default(),
            block: None,
            packed: 0,
            open: None,
        }
    }
}

fn dictionary_property(bytes: u64) -> u8 {
    (0..=40_u8)
        .find(|property| (2 | u64::from(property & 1)) << (u32::from(property / 2) + 11) >= bytes)
        .unwrap_or(40)
}

fn dictionary_size(property: u8) -> u32 {
    if property >= 40 {
        return u32::MAX;
    }
    ((2 | u64::from(property & 1)) << (u32::from(property / 2) + 11)) as u32
}

fn block_bytes(level: u32) -> usize {
    DICTIONARY_BYTES[level as usize].max(MIN_BLOCK_BYTES) as usize
}

fn encoder_bytes(level: u32) -> usize {
    (ENCODER_MIB[level as usize] * MIB) as usize
}

fn worker_bytes(level: u32) -> usize {
    encoder_bytes(level) + 3 * block_bytes(level)
}

fn encoder(level: u32) -> io::Result<Box<XzEncoder<Vec<u8>>>> {
    let mut options = LzmaOptions::new_preset(level).map_err(io::Error::other)?;
    options.dict_size(dictionary_size(dictionary_property(
        DICTIONARY_BYTES[level as usize],
    )));
    let mut chain = Filters::new();
    chain.lzma2(&options);
    let stream = Stream::new_raw_encoder(&chain).map_err(io::Error::other)?;
    Ok(Box::new(XzEncoder::new_stream(Vec::new(), stream)))
}

fn finish_block(encoder: XzEncoder<Vec<u8>>) -> io::Result<Vec<u8>> {
    let mut packed = encoder.finish()?;
    packed.pop();
    Ok(packed)
}

fn pack_block(level: u32, block: &[u8], halt: &Halt) -> io::Result<Vec<u8>> {
    let mut encoder = encoder(level)?;
    for part in block.chunks(FEED_BYTES) {
        halt.check()?;
        encoder.write_all(part)?;
    }
    finish_block(*encoder)
}

fn emit(sink: &mut dyn OutputSink, packed: &mut u64, bytes: &[u8]) -> io::Result<()> {
    sink.write_all(bytes)?;
    *packed += bytes.len() as u64;
    Ok(())
}

fn put_number(out: &mut Vec<u8>, value: u64) {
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

fn put_bits(out: &mut Vec<u8>, bits: &[bool]) {
    for chunk in bits.chunks(8) {
        out.push(
            chunk
                .iter()
                .enumerate()
                .fold(0_u8, |byte, (i, set)| byte | u8::from(*set) << (7 - i)),
        );
    }
}

fn put_property(out: &mut Vec<u8>, kind: u64, body: &[u8]) {
    put_number(out, kind);
    put_number(out, body.len() as u64);
    out.extend_from_slice(body);
}

impl SevenZWriter {
    fn drain(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        self.crew
            .drain(&mut |bytes| emit(sink, &mut self.packed, &bytes))
    }

    fn stream_held(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        let jobs = self.crew.jobs();
        if jobs > 1 {
            return self
                .crew
                .trim(2 * jobs, &mut |bytes| emit(sink, &mut self.packed, &bytes));
        }
        self.drain(sink)?;
        if let Some(Block::Held(held)) = &self.block {
            let mut encoder = encoder(self.level)?;
            for part in held.chunks(FEED_BYTES) {
                self.crew.halt().check()?;
                encoder.write_all(part)?;
            }
            self.block = Some(Block::Streamed(encoder, held.len()));
        }
        Ok(())
    }

    fn pack(&mut self, sink: &mut dyn OutputSink, mut bytes: &[u8]) -> io::Result<()> {
        self.stream_held(sink)?;
        let limit = block_bytes(self.level);
        while !bytes.is_empty() {
            let block = match &mut self.block {
                Some(block) => block,
                None if self.crew.jobs() > 1 => self.block.insert(Block::Held(Vec::new())),
                None => self.block.insert(Block::Streamed(encoder(self.level)?, 0)),
            };
            let filled = match block {
                Block::Held(held) => held.len(),
                Block::Streamed(_, filled) => *filled,
            };
            let (part, rest) = bytes.split_at(bytes.len().min(limit - filled));
            bytes = rest;
            match block {
                Block::Held(held) => held.extend_from_slice(part),
                Block::Streamed(encoder, filled) => {
                    encoder.write_all(part)?;
                    *filled += part.len();
                    let pending = encoder.get_mut();
                    emit(sink, &mut self.packed, pending)?;
                    pending.clear();
                }
            }
            if filled + part.len() == limit {
                self.close_block(sink)?;
            }
        }
        Ok(())
    }

    fn close_block(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        let level = self.level;
        match self.block.take() {
            Some(Block::Held(held)) => self.crew.push(
                held,
                move |block, halt| pack_block(level, &block, halt),
                &mut |bytes| emit(sink, &mut self.packed, &bytes),
            ),
            Some(Block::Streamed(encoder, _)) => {
                emit(sink, &mut self.packed, &finish_block(*encoder)?)
            }
            None => Ok(()),
        }
    }

    fn header(&self, property: u8) -> Vec<u8> {
        let mut out = Vec::new();
        put_number(&mut out, id::HEADER);
        if !self.subs.is_empty() {
            let total: u64 = self.subs.iter().map(|sub| sub.size).sum();
            put_number(&mut out, id::MAIN_STREAMS);
            put_number(&mut out, id::PACK_INFO);
            put_number(&mut out, 0);
            put_number(&mut out, 1);
            put_number(&mut out, id::SIZE);
            put_number(&mut out, self.packed);
            put_number(&mut out, id::END);
            put_number(&mut out, id::UNPACK_INFO);
            put_number(&mut out, id::FOLDER);
            put_number(&mut out, 1);
            out.push(0);
            put_number(&mut out, 1);
            if self.level == 0 {
                out.extend_from_slice(&[0x01, COPY_ID]);
            } else {
                out.extend_from_slice(&[0x21, LZMA2_ID, 1, property]);
            }
            put_number(&mut out, id::UNPACK_SIZES);
            put_number(&mut out, total);
            put_number(&mut out, id::END);
            put_number(&mut out, id::SUBSTREAMS);
            put_number(&mut out, id::NUM_UNPACK_STREAMS);
            put_number(&mut out, self.subs.len() as u64);
            if self.subs.len() > 1 {
                put_number(&mut out, id::SIZE);
                for sub in &self.subs[..self.subs.len() - 1] {
                    put_number(&mut out, sub.size);
                }
            }
            put_number(&mut out, id::CRC);
            out.push(1);
            for sub in &self.subs {
                out.extend_from_slice(&sub.crc.to_le_bytes());
            }
            put_number(&mut out, id::END);
            put_number(&mut out, id::END);
        }
        put_number(&mut out, id::FILES);
        put_number(&mut out, self.records.len() as u64);
        let empties: Vec<&Record> = self
            .records
            .iter()
            .filter(|record| record.content != Content::Stream)
            .collect();
        if !empties.is_empty() {
            let mut body = Vec::new();
            put_bits(
                &mut body,
                &self
                    .records
                    .iter()
                    .map(|record| record.content != Content::Stream)
                    .collect::<Vec<_>>(),
            );
            put_property(&mut out, id::EMPTY_STREAM, &body);
            if empties
                .iter()
                .any(|record| record.content == Content::Empty)
            {
                let mut body = Vec::new();
                put_bits(
                    &mut body,
                    &empties
                        .iter()
                        .map(|record| record.content == Content::Empty)
                        .collect::<Vec<_>>(),
                );
                put_property(&mut out, id::EMPTY_FILE, &body);
            }
        }
        let mut names = vec![0_u8];
        for record in &self.records {
            for unit in &record.name {
                names.extend_from_slice(&unit.to_le_bytes());
            }
            names.extend_from_slice(&[0, 0]);
        }
        put_property(&mut out, id::NAMES, &names);
        if self.records.iter().any(|record| record.modified.is_some()) {
            let defined: Vec<bool> = self
                .records
                .iter()
                .map(|record| record.modified.is_some())
                .collect();
            let mut body = Vec::new();
            if defined.iter().all(|set| *set) {
                body.push(1);
            } else {
                body.push(0);
                put_bits(&mut body, &defined);
            }
            body.push(0);
            for time in self.records.iter().filter_map(|record| record.modified) {
                body.extend_from_slice(&time.to_le_bytes());
            }
            put_property(&mut out, id::MODIFIED, &body);
        }
        let mut attributes = vec![1_u8, 0];
        for record in &self.records {
            attributes.extend_from_slice(&record.attributes.to_le_bytes());
        }
        put_property(&mut out, id::ATTRIBUTES, &attributes);
        put_number(&mut out, id::END);
        put_number(&mut out, id::END);
        out
    }
}

impl EntryWriter for SevenZWriter {
    fn caps(&self) -> &WriterCaps {
        &self.caps
    }

    fn prepare(&mut self, level: Option<u32>) {
        self.level = level.unwrap_or(DEFAULT_LEVEL).min(MAX_LEVEL);
        self.caps.stores = self.level == 0;
    }

    fn allot(&mut self, room: usize, jobs: usize, cancellation: &ConversionCancellation) {
        let fixed = WORKING_BYTES + self.names_bytes + block_bytes(self.level);
        let fitting = room.saturating_sub(fixed) / worker_bytes(self.level);
        self.crew.allot(jobs.min(fitting), cancellation);
    }

    fn begin(&mut self, sink: &mut dyn OutputSink, level: Option<u32>) -> io::Result<()> {
        self.prepare(level);
        sink.write_all(&[0; START_HEADER_BYTES as usize])
    }

    fn start_entry(&mut self, sink: &mut dyn OutputSink, entry: &Entry) -> io::Result<()> {
        let name = std::str::from_utf8(&entry.name).map_err(|_| {
            crate::error::ours_io(
                "7z holds only Unicode names, and an entry name is not valid UTF-8",
            )
        })?;
        self.stream_held(sink)?;
        let trimmed = name.trim_end_matches('/');
        let (type_bits, default_mode, body): (u32, u32, &[u8]) = match &entry.kind {
            EntryKind::Directory => (0o040_000, 0o755, &[]),
            EntryKind::Symlink { target } => (0o120_000, 0o777, target),
            EntryKind::File => (0o100_000, 0o644, &[]),
            _ => return Err(crate::error::ours_io("7z cannot hold this entry kind")),
        };
        let mode = type_bits | entry.mode.unwrap_or(default_mode) & 0o7777;
        let windows = if type_bits == 0o040_000 {
            DIRECTORY_ATTRIBUTE
        } else {
            ARCHIVE_ATTRIBUTE | entry.read_only_attribute()
        };
        let streamed = !body.is_empty() || matches!(entry.kind, EntryKind::File) && entry.size > 0;
        let content = match (&entry.kind, streamed) {
            (EntryKind::Directory, _) => Content::Directory,
            (_, true) => Content::Stream,
            _ => Content::Empty,
        };
        let record = Record {
            name: trimmed.encode_utf16().collect(),
            content,
            attributes: windows | UNIX_EXTENSION | mode << 16,
            modified: entry.modified.map(to_filetime),
        };
        self.names_bytes += trimmed.len() * 2 + RECORD_OVERHEAD_BYTES;
        let streamed = record.content == Content::Stream;
        self.records.push(record);
        if streamed {
            self.open = Some(Open {
                crc: Crc::new(),
                size: 0,
            });
            if !body.is_empty() {
                self.write_body(sink, body)?;
            }
        }
        Ok(())
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        let open = self
            .open
            .as_mut()
            .ok_or_else(|| crate::error::ours_io("no 7z entry is open"))?;
        open.crc.update(bytes);
        open.size += bytes.len() as u64;
        if self.level == 0 {
            return emit(sink, &mut self.packed, bytes);
        }
        self.pack(sink, bytes)
    }

    fn finish_entry(&mut self, _sink: &mut dyn OutputSink) -> io::Result<()> {
        if let Some(open) = self.open.take() {
            self.subs.push(Sub {
                size: open.size,
                crc: open.crc.sum(),
            });
        }
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        let mut property = 0;
        if self.level > 0 {
            self.stream_held(sink)?;
            self.close_block(sink)?;
            self.drain(sink)?;
            emit(sink, &mut self.packed, &[LZMA2_END])?;
            property = dictionary_property(DICTIONARY_BYTES[self.level as usize]);
        }
        let header = self.header(property);
        sink.write_all(&header)?;
        let mut start = Vec::with_capacity(20);
        start.extend_from_slice(&self.packed.to_le_bytes());
        start.extend_from_slice(&(header.len() as u64).to_le_bytes());
        start.extend_from_slice(&crc32(&header).to_le_bytes());
        let mut signature = Vec::with_capacity(START_HEADER_BYTES as usize);
        signature.extend_from_slice(&SIGNATURE);
        signature.extend_from_slice(&[0, FORMAT_MINOR_VERSION]);
        signature.extend_from_slice(&crc32(&start).to_le_bytes());
        signature.extend_from_slice(&start);
        sink.seek(SeekFrom::Start(0))?;
        sink.write_all(&signature)?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        let packing = match (self.level, self.crew.jobs()) {
            (0, _) => 0,
            (level, 1) => encoder_bytes(level),
            (level, jobs) => block_bytes(level) + jobs * worker_bytes(level),
        };
        WORKING_BYTES + self.names_bytes + packing
    }
}
