use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, SeekFrom};

use image::{ImageDecoder, Limits};

use crate::png_decoder::PngDecoder;

const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const IMAGE_DATA_START: [u8; 12] = *b"\0\0\0\0IDAT\x35\xaf\x06\x1e";
const PROBE_ALLOC_BYTES: u64 = 4 * 1024 * 1024;
const MAX_CHUNK_DATA_BYTES: u32 = 2 * 1024 * 1024;
const SCAN_BUFFER_BYTES: usize = 64 * 1024;
const MAX_WHOLE_CHUNK_BYTES: u64 = MAX_CHUNK_DATA_BYTES as u64 + 12;
const MAX_PREALLOCATED_CUTS: usize = 4096;

pub(crate) struct Spliced<R> {
    inner: R,
    starts: Vec<u64>,
    removed: Vec<u64>,
    position: u64,
    inner_at: u64,
    length: u64,
}

impl<R> Spliced<R> {
    fn passed(&self, position: u64) -> usize {
        self.starts.partition_point(|&start| start <= position)
    }

    fn physical(&self, position: u64) -> u64 {
        position
            + self
                .passed(position)
                .checked_sub(1)
                .map_or(0, |cut| self.removed[cut])
    }
}

impl<R: BufRead + Seek> Read for Spliced<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let read = available.len().min(buf.len());
        buf[..read].copy_from_slice(&available[..read]);
        self.consume(read);
        Ok(read)
    }
}

impl<R: BufRead + Seek> BufRead for Spliced<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        let room = if self.starts.is_empty() {
            None
        } else {
            let at = self.physical(self.position);
            if at != self.inner_at {
                self.inner.seek(SeekFrom::Start(at))?;
                self.inner_at = at;
            }
            self.starts
                .get(self.passed(self.position))
                .map(|&start| (start - self.position) as usize)
        };
        let buf = self.inner.fill_buf()?;
        Ok(room.map_or(buf, |room| &buf[..buf.len().min(room)]))
    }

    fn consume(&mut self, amount: usize) {
        self.inner.consume(amount);
        self.position += amount as u64;
        self.inner_at += amount as u64;
    }
}

impl<R: BufRead + Seek> Seek for Spliced<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        if self.starts.is_empty() {
            return self.inner.seek(to);
        }
        let target = match to {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            SeekFrom::End(delta) => self.length.checked_add_signed(delta),
        };
        self.position = target
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before start"))?;
        Ok(self.position)
    }
}

pub(crate) fn without_oversized_iccp<R: BufRead + Seek>(mut inner: R) -> io::Result<Spliced<R>> {
    let total = inner.seek(SeekFrom::End(0))?;
    let cuts = oversized_chunks(&mut inner, total)?;
    inner.rewind()?;
    let mut starts = Vec::with_capacity(cuts.len().min(MAX_PREALLOCATED_CUTS));
    let mut removed: Vec<u64> = Vec::with_capacity(cuts.len().min(MAX_PREALLOCATED_CUTS));
    for &(start, length) in &cuts {
        let before = removed.last().copied().unwrap_or(0);
        starts.push(start - before);
        removed.push(before + length);
    }
    Ok(Spliced {
        inner,
        length: total - removed.last().copied().unwrap_or(0),
        starts,
        removed,
        position: 0,
        inner_at: 0,
    })
}

fn oversized_chunks<R: Read + Seek>(inner: &mut R, total: u64) -> io::Result<Vec<(u64, u64)>> {
    let mut cuts: Vec<(u64, u64)> = Vec::new();
    let mut reader = BufReader::with_capacity(SCAN_BUFFER_BYTES, inner);
    let mut signature = [0u8; 8];
    reader.rewind()?;
    if reader.read_exact(&mut signature).is_err() || signature != SIGNATURE {
        return Ok(cuts);
    }
    let mut header_chunk = Vec::new();
    let mut seen_profile = false;
    let mut at = 8u64;
    while at + 12 <= total {
        let mut head = [0u8; 8];
        reader.read_exact(&mut head)?;
        let data_length = u32::from_be_bytes(head[..4].try_into().unwrap());
        let end = at + 12 + u64::from(data_length);
        let kind = &head[4..];
        if end > total || matches!(kind, b"IDAT" | b"IEND") {
            break;
        }
        let is_header = kind == b"IHDR" && data_length == 13;
        let is_profile = kind == b"iCCP";
        let probed = is_profile && !seen_profile && data_length <= MAX_CHUNK_DATA_BYTES;
        if is_header || probed {
            let mut whole = head.to_vec();
            whole.resize((end - at).min(MAX_WHOLE_CHUNK_BYTES) as usize, 0);
            reader.read_exact(&mut whole[8..])?;
            if is_header {
                header_chunk = whole;
            } else if is_dropped_by_decoder(&header_chunk, &whole) {
                cut(&mut cuts, at, end - at);
            }
        } else {
            if is_profile {
                cut(&mut cuts, at, end - at);
            }
            reader.seek_relative(i64::from(data_length) + 4)?;
        }
        seen_profile |= is_profile;
        at = end;
    }
    Ok(cuts)
}

fn cut(cuts: &mut Vec<(u64, u64)>, start: u64, length: u64) {
    match cuts.last_mut() {
        Some((previous, previous_length)) if *previous + *previous_length == start => {
            *previous_length += length;
        }
        _ => cuts.push((start, length)),
    }
}

fn is_dropped_by_decoder(header_chunk: &[u8], profile_chunk: &[u8]) -> bool {
    if header_chunk.is_empty() {
        return false;
    }
    let probe = [
        SIGNATURE.as_slice(),
        header_chunk,
        profile_chunk,
        IMAGE_DATA_START.as_slice(),
    ]
    .concat();
    let mut limits = Limits::no_limits();
    limits.max_alloc = Some(PROBE_ALLOC_BYTES);
    PngDecoder::with_limits(Cursor::new(probe), limits)
        .and_then(|mut decoder| decoder.icc_profile())
        .is_ok_and(|profile| profile.is_none())
}
