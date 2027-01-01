use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};

use super::bytes::{damaged, unsupported, Bytes};
use super::error::CodecError;

const CAPTURE: &[u8; 4] = b"OggS";
const HEADER_BYTES: usize = 27;
const CONTINUED: u8 = 1;
pub(crate) const FIRST: u8 = 2;
pub(crate) const LAST: u8 = 4;
const NO_GRANULE: u64 = u64::MAX;
pub(super) const CHAINED: &str = "the file chains several Ogg streams one after another; Iqleb converts an Ogg file that holds one Vorbis stream";
const INTERLEAVED: &str = "the file holds several Ogg streams, such as video with audio or chained recordings; Iqleb converts an Ogg file that holds one Vorbis stream";
pub(crate) const MAX_SEGMENTS: usize = 255;
const MAX_BODY_BYTES: usize = 255 * 255;
pub(super) const MAX_PAGE_BYTES: usize = HEADER_BYTES + MAX_SEGMENTS + MAX_BODY_BYTES;
const TAIL_WINDOW: usize = 4 * MAX_PAGE_BYTES;

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = (index as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 0x8000_0000 != 0 {
                (value << 1) ^ 0x04C1_1DB7
            } else {
                value << 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

fn crc(parts: &[&[u8]]) -> u32 {
    parts
        .iter()
        .flat_map(|part| part.iter())
        .fold(0, |crc, byte| {
            (crc << 8) ^ CRC_TABLE[((crc >> 24) as u8 ^ byte) as usize]
        })
}

#[derive(Debug)]
pub(super) struct Page {
    pub flags: u8,
    pub granule: u64,
    pub serial: u32,
    pub sequence: u32,
    pub lacing: Vec<u8>,
    pub body: Vec<u8>,
}

impl Page {
    pub fn first(&self) -> bool {
        self.flags & FIRST != 0
    }

    pub fn last(&self) -> bool {
        self.flags & LAST != 0
    }

    pub fn granule(&self) -> Option<u64> {
        (self.granule != NO_GRANULE).then_some(self.granule)
    }
}

fn header_fields(header: &[u8; HEADER_BYTES]) -> Result<(u8, u64, u32, u32, u32), CodecError> {
    let mut fields = Bytes::new(header);
    if fields.take(4)? != CAPTURE {
        return Err(damaged(
            "an Ogg page does not start with the OggS capture pattern",
        ));
    }
    if fields.take(1)?[0] != 0 {
        return Err(damaged(
            "an Ogg page uses an unknown stream structure version",
        ));
    }
    let flags = fields.take(1)?[0];
    if flags & !(CONTINUED | FIRST | LAST) != 0 {
        return Err(damaged("an Ogg page sets an unknown header flag"));
    }
    Ok((
        flags,
        fields.u64_le()?,
        fields.u32_le()?,
        fields.u32_le()?,
        fields.u32_le()?,
    ))
}

fn checked(header: [u8; HEADER_BYTES], lacing: Vec<u8>, body: Vec<u8>) -> Result<Page, CodecError> {
    let (flags, granule, serial, sequence, stored) = header_fields(&header)?;
    let mut zeroed = header;
    zeroed[22..26].fill(0);
    if crc(&[&zeroed, &lacing, &body]) != stored {
        return Err(damaged("an Ogg page fails its checksum"));
    }
    Ok(Page {
        flags,
        granule,
        serial,
        sequence,
        lacing,
        body,
    })
}

fn read_full<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<usize, CodecError> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(filled)
}

pub(super) fn read_page<R: Read>(reader: &mut R) -> Result<Option<Page>, CodecError> {
    let mut header = [0; HEADER_BYTES];
    match read_full(reader, &mut header)? {
        0 => return Ok(None),
        HEADER_BYTES => {}
        _ => return Err(damaged("the file ends inside an Ogg page header")),
    }
    header_fields(&header)?;
    let segments = usize::from(header[26]);
    let mut lacing = vec![0; segments.min(MAX_SEGMENTS)];
    if read_full(reader, &mut lacing)? != lacing.len() {
        return Err(damaged("the file ends inside an Ogg page header"));
    }
    let size: usize = lacing.iter().map(|value| usize::from(*value)).sum();
    let mut body = vec![0; size.min(MAX_BODY_BYTES)];
    if read_full(reader, &mut body)? != body.len() {
        return Err(damaged("the file ends inside an Ogg page"));
    }
    checked(header, lacing, body).map(Some)
}

pub(super) fn parse_page(bytes: &[u8]) -> Option<Page> {
    let header: [u8; HEADER_BYTES] = bytes.get(..HEADER_BYTES)?.try_into().ok()?;
    let segments = usize::from(header[26]);
    let lacing = bytes.get(HEADER_BYTES..HEADER_BYTES + segments)?.to_vec();
    let start = HEADER_BYTES + segments;
    let size: usize = lacing.iter().map(|value| usize::from(*value)).sum();
    let body = bytes.get(start..start + size)?.to_vec();
    checked(header, lacing, body).ok()
}

pub(super) fn last_granule(
    file: &mut BufReader<File>,
    len: u64,
    serial: u32,
) -> Result<Option<u64>, CodecError> {
    let window = len.min(TAIL_WINDOW as u64);
    let resume = file.stream_position()?;
    file.seek(SeekFrom::Start(len - window))?;
    let mut tail = vec![0; (window as usize).min(TAIL_WINDOW)];
    if read_full(file, &mut tail)? != tail.len() {
        return Err(damaged("the file ends while its last Ogg pages are read"));
    }
    file.seek(SeekFrom::Start(resume))?;
    let mut found = None;
    let mut at = 0;
    while let Some(offset) = tail[at..].windows(4).position(|bytes| bytes == CAPTURE) {
        let start = at + offset;
        at = start + 1;
        let Some(page) = parse_page(&tail[start..]) else {
            continue;
        };
        if page.serial != serial {
            return Err(unsupported(INTERLEAVED));
        }
        if let Some(granule) = page.granule() {
            found = Some(granule);
        }
    }
    Ok(found)
}

pub(super) struct PagePackets {
    pub packets: Vec<Vec<u8>>,
    pub granule: Option<u64>,
    pub last: bool,
}

pub(super) struct PacketReader {
    file: BufReader<File>,
    serial: u32,
    next_sequence: u32,
    partial: Vec<u8>,
    max_packet: usize,
    ended: bool,
}

impl PacketReader {
    pub fn new(file: BufReader<File>, first: &Page, max_packet: usize) -> Self {
        Self {
            file,
            serial: first.serial,
            next_sequence: first.sequence,
            partial: Vec::new(),
            max_packet,
            ended: false,
        }
    }

    pub fn buffered_bytes(&self) -> usize {
        self.partial.capacity()
    }

    pub fn set_max_packet(&mut self, max_packet: usize) {
        self.max_packet = max_packet;
    }

    pub fn next_page(&mut self, page: Option<Page>) -> Result<Option<PagePackets>, CodecError> {
        let page = match page {
            Some(page) => page,
            None => match read_page(&mut self.file)? {
                Some(page) => page,
                None if self.partial.is_empty() => return Ok(None),
                None => return Err(damaged("the file ends inside an Ogg packet")),
            },
        };
        if self.ended {
            return Err(unsupported(CHAINED));
        }
        if page.serial != self.serial {
            return Err(unsupported(INTERLEAVED));
        }
        if page.sequence != self.next_sequence {
            return Err(damaged("an Ogg page is missing or out of order"));
        }
        self.next_sequence = page.sequence.wrapping_add(1);
        let continued = page.flags & CONTINUED != 0;
        if continued != !self.partial.is_empty() {
            return Err(damaged(
                "an Ogg page does not continue the packet the previous page left open",
            ));
        }
        let mut packets = Vec::new();
        let mut at = 0;
        for lace in &page.lacing {
            let lace = usize::from(*lace);
            if self.partial.len() + lace > self.max_packet {
                return Err(damaged(format!(
                    "an Ogg packet is larger than the {} bytes Iqleb reads in one packet",
                    self.max_packet
                )));
            }
            self.partial.extend_from_slice(&page.body[at..at + lace]);
            at += lace;
            if lace < 255 {
                packets.push(std::mem::take(&mut self.partial));
            }
        }
        self.ended = page.last();
        if self.ended && !self.partial.is_empty() {
            return Err(damaged("the stream ends inside an Ogg packet"));
        }
        if !packets.is_empty() && page.granule().is_none() {
            return Err(damaged(
                "an Ogg page ends a packet but carries no granule position",
            ));
        }
        Ok(Some(PagePackets {
            granule: page.granule().filter(|_| !packets.is_empty()),
            packets,
            last: self.ended,
        }))
    }

    pub fn exhausted(&mut self) -> Result<bool, CodecError> {
        Ok(self.file.fill_buf()?.is_empty())
    }

    pub fn only_zeros_left(&mut self) -> Result<bool, CodecError> {
        loop {
            let held = self.file.fill_buf()?;
            let length = held.len();
            if length == 0 {
                return Ok(true);
            }
            if held.iter().any(|byte| *byte != 0) {
                return Ok(false);
            }
            self.file.consume(length);
        }
    }
}

pub(crate) fn segments_of(packet_len: usize) -> usize {
    packet_len / 255 + 1
}

pub(crate) fn page_bytes(
    flags: u8,
    granule: Option<u64>,
    serial: u32,
    sequence: u32,
    packets: &[&[u8]],
) -> Vec<u8> {
    let mut lacing = Vec::new();
    for packet in packets {
        lacing.extend_from_slice(&[255; MAX_SEGMENTS][..(packet.len() / 255).min(MAX_SEGMENTS)]);
        lacing.push((packet.len() % 255) as u8);
    }
    let body: Vec<u8> = packets
        .iter()
        .flat_map(|packet| packet.iter().copied())
        .collect();
    let mut header = Vec::with_capacity(MAX_PAGE_BYTES);
    header.extend_from_slice(CAPTURE);
    header.push(0);
    header.push(flags);
    header.extend_from_slice(&granule.unwrap_or(NO_GRANULE).to_le_bytes());
    header.extend_from_slice(&serial.to_le_bytes());
    header.extend_from_slice(&sequence.to_le_bytes());
    header.extend_from_slice(&[0; 4]);
    header.push(lacing.len() as u8);
    let checksum = crc(&[&header, &lacing, &body]);
    header[22..26].copy_from_slice(&checksum.to_le_bytes());
    header.extend_from_slice(&lacing);
    header.extend_from_slice(&body);
    header
}
