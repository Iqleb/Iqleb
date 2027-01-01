use std::io::{self, SeekFrom};

use flate2::Crc;

use super::deflate::{pack, Deflater, Part, PIECE_BYTES, WINDOW_BYTES};
use super::dos_time::{dos_range, to_dos};
use super::{
    CENTRAL_SIGNATURE, EOCD_SIGNATURE, LOCAL_SIGNATURE, ZIP64_EOCD_SIGNATURE,
    ZIP64_LOCATOR_SIGNATURE,
};
use crate::archive::crew::Crew;
use crate::archive::entry::{Entry, EntryKind, TimeResolution};
use crate::archive::pipeline::{EntryWriter, WriterCaps};
use crate::archive::OutputSink;
use crate::cancel::ConversionCancellation;

const DEFAULT_LEVEL: u32 = 6;
const ZIP64_THRESHOLD: u64 = 0xf000_0000;
const MAX_SYMLINK_TARGET_BYTES: usize = 4096;
const LIMIT32: u64 = 0xffff_ffff;
const UNIX_HOST: u16 = 3 << 8;
const UTF8_FLAG: u16 = 1 << 11;
const RECORD_OVERHEAD_BYTES: usize = 96;
const WORKING_BYTES: usize = 320 * 1024;
const JOB_BYTES: usize = 256 * 1024;
const HELD_BYTES: usize = 960 * 1024;
const WORKER_BYTES: usize = 2560 * 1024;
const PART_OVERHEAD_BYTES: usize = 256;

pub(super) struct Central {
    name: Vec<u8>,
    flags: u16,
    method: u16,
    date: u16,
    time: u16,
    crc: u32,
    compressed: u64,
    size: u64,
    external: u32,
    offset: u64,
    zip64_local: bool,
    unix_time: Vec<u8>,
}

enum Body {
    Stored,
    Streamed(Box<Deflater>, usize),
    Pieces,
}

struct Open {
    central: Central,
    crc: Crc,
    body: Body,
    held: Vec<u8>,
    dictionary: Vec<u8>,
}

#[derive(Default)]
struct Layout {
    entries: Vec<Central>,
    offset: u64,
    packed: u64,
}

pub struct ZipWriter {
    caps: WriterCaps,
    level: u32,
    layout: Layout,
    names_bytes: usize,
    open: Option<Open>,
    crew: Crew<Vec<Part>>,
    job: Vec<Part>,
    job_bytes: usize,
    sharing: bool,
}

impl Default for ZipWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl ZipWriter {
    pub fn new() -> Self {
        Self {
            caps: WriterCaps {
                format: "ZIP",
                time: TimeResolution::TwoSeconds,
                time_range: dos_range(),
                modes: true,
                owners: false,
                xattrs: false,
                symlinks: true,
                levels: Some((0, 9)),
                stores: false,
                single_entry: false,
            },
            level: DEFAULT_LEVEL,
            layout: Layout::default(),
            names_bytes: 0,
            open: None,
            crew: Crew::default(),
            job: Vec::new(),
            job_bytes: 0,
            sharing: false,
        }
    }
}

fn version(zip64: bool) -> u16 {
    if zip64 {
        45
    } else {
        20
    }
}

fn unix_time_field(entry: &Entry) -> Vec<u8> {
    let Some(seconds) = entry
        .modified
        .filter(|_| !entry.zoneless_time)
        .and_then(|time| i32::try_from(time.seconds).ok())
    else {
        return Vec::new();
    };
    let mut field = Vec::with_capacity(9);
    field.extend_from_slice(&0x5455_u16.to_le_bytes());
    field.extend_from_slice(&5_u16.to_le_bytes());
    field.push(1);
    field.extend_from_slice(&seconds.to_le_bytes());
    field
}

fn clipped(value: u64) -> u32 {
    value.min(LIMIT32) as u32
}

impl Layout {
    fn body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        self.packed += bytes.len() as u64;
        sink.write_all(bytes)
    }

    fn write_all(&mut self, sink: &mut dyn OutputSink, parts: Vec<Part>) -> io::Result<()> {
        parts
            .into_iter()
            .try_for_each(|part| self.write(sink, part))
    }

    fn write(&mut self, sink: &mut dyn OutputSink, part: Part) -> io::Result<()> {
        match part {
            Part::Header(bytes) => {
                self.offset = sink.stream_position()?;
                self.packed = 0;
                sink.write_all(&bytes)
            }
            Part::Body(bytes) | Part::Piece { bytes, .. } => self.body(sink, &bytes),
            Part::End(central) => self.end(sink, *central),
        }
    }

    fn end(&mut self, sink: &mut dyn OutputSink, mut central: Central) -> io::Result<()> {
        central.offset = self.offset;
        central.compressed = self.packed;
        if !central.zip64_local && (central.size >= LIMIT32 || central.compressed >= LIMIT32) {
            return Err(crate::error::ours_io(
                "a ZIP entry grew past 4 GiB without a ZIP64 header",
            ));
        }
        let end = sink.stream_position()?;
        sink.seek(SeekFrom::Start(central.offset + 14))?;
        let mut fields = Vec::with_capacity(12);
        fields.extend_from_slice(&central.crc.to_le_bytes());
        if central.zip64_local {
            fields.extend_from_slice(&[0xff; 8]);
        } else {
            fields.extend_from_slice(&(central.compressed as u32).to_le_bytes());
            fields.extend_from_slice(&(central.size as u32).to_le_bytes());
        }
        sink.write_all(&fields)?;
        if central.zip64_local {
            sink.seek(SeekFrom::Start(
                central.offset + 30 + central.name.len() as u64 + 4,
            ))?;
            sink.write_all(&central.size.to_le_bytes())?;
            sink.write_all(&central.compressed.to_le_bytes())?;
        }
        sink.seek(SeekFrom::Start(end))?;
        self.entries.push(central);
        Ok(())
    }
}

impl ZipWriter {
    fn send(&mut self, sink: &mut dyn OutputSink, part: Part) -> io::Result<()> {
        if !self.sharing {
            return self.layout.write(sink, part);
        }
        self.job_bytes += part.bytes() + PART_OVERHEAD_BYTES;
        let closes = matches!(part, Part::Piece { .. } | Part::End(_));
        self.job.push(part);
        if closes && self.job_bytes >= JOB_BYTES {
            self.close_job(sink)?;
        }
        Ok(())
    }

    fn close_job(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        self.job_bytes = 0;
        let level = self.level;
        self.crew.push(
            std::mem::take(&mut self.job),
            move |parts, halt| pack(level, parts, halt),
            &mut |parts| self.layout.write_all(sink, parts),
        )
    }

    fn drain(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        if !self.job.is_empty() {
            self.close_job(sink)?;
        }
        self.crew
            .drain(&mut |parts| self.layout.write_all(sink, parts))
    }

    fn send_held(
        &mut self,
        sink: &mut dyn OutputSink,
        open: &mut Open,
        last: bool,
    ) -> io::Result<()> {
        let part = match &mut open.body {
            Body::Stored => return Ok(()),
            Body::Streamed(deflater, windows) => {
                let mut packed = Vec::new();
                deflater.feed(&open.held, &mut packed)?;
                *windows += 1;
                if last || *windows == PIECE_BYTES / WINDOW_BYTES {
                    deflater.end_piece(last, &mut packed)?;
                    *windows = 0;
                    if !last {
                        **deflater = Deflater::new(self.level, &open.held)?;
                    }
                }
                open.held.clear();
                Part::Body(packed)
            }
            Body::Pieces => {
                let bytes = std::mem::take(&mut open.held);
                let next = bytes[bytes.len().saturating_sub(WINDOW_BYTES)..].to_vec();
                Part::Piece {
                    dictionary: std::mem::replace(&mut open.dictionary, next),
                    bytes,
                    last,
                }
            }
        };
        self.send(sink, part)
    }
}

impl EntryWriter for ZipWriter {
    fn caps(&self) -> &WriterCaps {
        &self.caps
    }

    fn prepare(&mut self, level: Option<u32>) {
        self.level = level.unwrap_or(DEFAULT_LEVEL);
        self.caps.stores = self.level == 0;
    }

    fn allot(&mut self, room: usize, jobs: usize, cancellation: &ConversionCancellation) {
        let fixed = WORKING_BYTES + self.names_bytes + HELD_BYTES;
        let fitting = room.saturating_sub(fixed) / WORKER_BYTES;
        self.crew.allot(jobs.min(fitting), cancellation);
    }

    fn begin(&mut self, _sink: &mut dyn OutputSink, level: Option<u32>) -> io::Result<()> {
        self.prepare(level);
        Ok(())
    }

    fn start_entry(&mut self, sink: &mut dyn OutputSink, entry: &Entry) -> io::Result<()> {
        let mut name = entry.name.clone();
        let (type_bits, default_mode, body): (u32, u32, &[u8]) = match &entry.kind {
            EntryKind::Directory => {
                if name.last() != Some(&b'/') {
                    name.push(b'/');
                }
                (0o040000, 0o755, &[])
            }
            EntryKind::Symlink { target } if target.len() > MAX_SYMLINK_TARGET_BYTES => {
                return Err(crate::error::ours_io(
                    "a symbolic link target is longer than the 4,096 bytes ZIP output holds",
                ))
            }
            EntryKind::Symlink { target } => (0o120000, 0o777, target),
            EntryKind::File => (0o100000, 0o644, &[]),
            _ => return Err(crate::error::ours_io("ZIP cannot hold this entry kind")),
        };
        let deflate = matches!(entry.kind, EntryKind::File) && entry.size > 0 && self.level > 0;
        let zip64_local = entry.size > ZIP64_THRESHOLD;
        let non_ascii = !name.is_ascii() && std::str::from_utf8(&name).is_ok();
        let (date, time) = to_dos(entry.modified);
        let directory_attribute = u32::from(type_bits == 0o040000) * 0x10;
        let central = Central {
            flags: if non_ascii { UTF8_FLAG } else { 0 },
            method: if deflate { 8 } else { 0 },
            date,
            time,
            crc: 0,
            compressed: 0,
            size: 0,
            external: (type_bits | entry.mode.unwrap_or(default_mode) & 0o7777) << 16
                | directory_attribute
                | entry.read_only_attribute(),
            offset: 0,
            zip64_local,
            unix_time: unix_time_field(entry),
            name,
        };
        let mut header = Vec::new();
        header.extend_from_slice(&LOCAL_SIGNATURE.to_le_bytes());
        header.extend_from_slice(&version(zip64_local).to_le_bytes());
        header.extend_from_slice(&central.flags.to_le_bytes());
        header.extend_from_slice(&central.method.to_le_bytes());
        header.extend_from_slice(&central.time.to_le_bytes());
        header.extend_from_slice(&central.date.to_le_bytes());
        header.extend_from_slice(&[0; 12]);
        header.extend_from_slice(&(central.name.len() as u16).to_le_bytes());
        let zip64_len = if zip64_local { 20 } else { 0 };
        header.extend_from_slice(&((zip64_len + central.unix_time.len()) as u16).to_le_bytes());
        header.extend_from_slice(&central.name);
        if zip64_local {
            header.extend_from_slice(&1_u16.to_le_bytes());
            header.extend_from_slice(&16_u16.to_le_bytes());
            header.extend_from_slice(&[0; 16]);
        }
        header.extend_from_slice(&central.unix_time);
        self.names_bytes += central.name.len() + RECORD_OVERHEAD_BYTES;
        let sharing = self.level > 0 && self.crew.jobs() > 1;
        if self.sharing && !sharing {
            self.drain(sink)?;
        } else {
            self.crew.trim(2 * self.crew.jobs(), &mut |parts| {
                self.layout.write_all(sink, parts)
            })?;
        }
        self.sharing = sharing;
        self.send(sink, Part::Header(header))?;
        let mut open = Open {
            central,
            crc: Crc::new(),
            body: match (deflate, sharing) {
                (false, _) => Body::Stored,
                (true, true) => Body::Pieces,
                (true, false) => Body::Streamed(Box::new(Deflater::new(self.level, &[])?), 0),
            },
            held: Vec::new(),
            dictionary: Vec::new(),
        };
        if !body.is_empty() {
            open.crc.update(body);
            open.central.size = body.len() as u64;
            self.send(sink, Part::Body(body.to_vec()))?;
        }
        self.open = Some(open);
        Ok(())
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, mut bytes: &[u8]) -> io::Result<()> {
        let mut open = self
            .open
            .take()
            .ok_or_else(|| crate::error::ours_io("no ZIP entry is open"))?;
        open.crc.update(bytes);
        open.central.size += bytes.len() as u64;
        let limit = match open.body {
            Body::Stored if self.sharing => {
                self.send(sink, Part::Body(bytes.to_vec()))?;
                0
            }
            Body::Stored => {
                self.layout.body(sink, bytes)?;
                0
            }
            Body::Streamed(..) => WINDOW_BYTES,
            Body::Pieces => PIECE_BYTES,
        };
        while limit > 0 && !bytes.is_empty() {
            if open.held.len() == limit {
                self.send_held(sink, &mut open, false)?;
            }
            let (part, rest) = bytes.split_at(bytes.len().min(limit - open.held.len()));
            open.held.extend_from_slice(part);
            bytes = rest;
        }
        self.open = Some(open);
        Ok(())
    }

    fn finish_entry(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        let mut open = self
            .open
            .take()
            .ok_or_else(|| crate::error::ours_io("no ZIP entry is open"))?;
        self.send_held(sink, &mut open, true)?;
        open.central.crc = open.crc.sum();
        self.send(sink, Part::End(Box::new(open.central)))
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        self.drain(sink)?;
        let start = sink.stream_position()?;
        for central in &self.layout.entries {
            let wide_sizes =
                central.zip64_local || central.size >= LIMIT32 || central.compressed >= LIMIT32;
            let wide_offset = central.offset >= LIMIT32;
            let mut extra = Vec::new();
            if wide_sizes {
                extra.extend_from_slice(&central.size.to_le_bytes());
                extra.extend_from_slice(&central.compressed.to_le_bytes());
            }
            if wide_offset {
                extra.extend_from_slice(&central.offset.to_le_bytes());
            }
            let zip64 = !extra.is_empty();
            let mut record = Vec::new();
            record.extend_from_slice(&CENTRAL_SIGNATURE.to_le_bytes());
            record.extend_from_slice(&(UNIX_HOST | version(zip64)).to_le_bytes());
            record.extend_from_slice(&version(zip64).to_le_bytes());
            record.extend_from_slice(&central.flags.to_le_bytes());
            record.extend_from_slice(&central.method.to_le_bytes());
            record.extend_from_slice(&central.time.to_le_bytes());
            record.extend_from_slice(&central.date.to_le_bytes());
            record.extend_from_slice(&central.crc.to_le_bytes());
            let (compressed, size) = if wide_sizes {
                (u32::MAX, u32::MAX)
            } else {
                (central.compressed as u32, central.size as u32)
            };
            record.extend_from_slice(&compressed.to_le_bytes());
            record.extend_from_slice(&size.to_le_bytes());
            record.extend_from_slice(&(central.name.len() as u16).to_le_bytes());
            let extra_len = if zip64 { extra.len() + 4 } else { 0 } + central.unix_time.len();
            record.extend_from_slice(&(extra_len as u16).to_le_bytes());
            record.extend_from_slice(&[0; 6]);
            record.extend_from_slice(&central.external.to_le_bytes());
            record.extend_from_slice(&clipped(central.offset).to_le_bytes());
            record.extend_from_slice(&central.name);
            if zip64 {
                record.extend_from_slice(&1_u16.to_le_bytes());
                record.extend_from_slice(&(extra.len() as u16).to_le_bytes());
                record.extend_from_slice(&extra);
            }
            record.extend_from_slice(&central.unix_time);
            sink.write_all(&record)?;
        }
        let end = sink.stream_position()?;
        let count = self.layout.entries.len() as u64;
        let size = end - start;
        let mut tail = Vec::with_capacity(98);
        if count >= 0xffff || size >= LIMIT32 || start >= LIMIT32 {
            tail.extend_from_slice(&ZIP64_EOCD_SIGNATURE.to_le_bytes());
            tail.extend_from_slice(&44_u64.to_le_bytes());
            tail.extend_from_slice(&(UNIX_HOST | 45).to_le_bytes());
            tail.extend_from_slice(&45_u16.to_le_bytes());
            tail.extend_from_slice(&[0; 8]);
            tail.extend_from_slice(&count.to_le_bytes());
            tail.extend_from_slice(&count.to_le_bytes());
            tail.extend_from_slice(&size.to_le_bytes());
            tail.extend_from_slice(&start.to_le_bytes());
            tail.extend_from_slice(&ZIP64_LOCATOR_SIGNATURE.to_le_bytes());
            tail.extend_from_slice(&0_u32.to_le_bytes());
            tail.extend_from_slice(&end.to_le_bytes());
            tail.extend_from_slice(&1_u32.to_le_bytes());
        }
        let short_count = count.min(0xffff) as u16;
        tail.extend_from_slice(&EOCD_SIGNATURE.to_le_bytes());
        tail.extend_from_slice(&[0; 4]);
        tail.extend_from_slice(&short_count.to_le_bytes());
        tail.extend_from_slice(&short_count.to_le_bytes());
        tail.extend_from_slice(&clipped(size).to_le_bytes());
        tail.extend_from_slice(&clipped(start).to_le_bytes());
        tail.extend_from_slice(&[0; 2]);
        sink.write_all(&tail)
    }

    fn working_set_bytes(&self) -> usize {
        let packing = match self.crew.jobs() {
            jobs if jobs > 1 && self.level > 0 => HELD_BYTES + jobs * WORKER_BYTES,
            _ => 0,
        };
        WORKING_BYTES + self.names_bytes + packing
    }
}
