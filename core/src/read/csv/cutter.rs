use std::io::Read;
use std::ops::RangeInclusive;

use super::reader::BATCH_BYTES;
use super::separators::{field_ends, Ends};

const READ_BYTES: usize = 128 * 1024;
const MOST_KEPT_BYTES: usize = BATCH_BYTES / 4;
const LONGEST_CUT: usize = 2 * BATCH_BYTES;

pub(super) type Chunk = (Vec<u8>, RangeInclusive<usize>);

pub(super) enum Cut {
    Records(Chunk),
    Refused,
}

pub(super) struct Cutter<R> {
    input: R,
    delimiter: u8,
    rows: usize,
    grown_rows: usize,
    header: Option<usize>,
    batch_bytes: usize,
    fed: usize,
    rest: Vec<u8>,
    spare: Vec<Vec<u8>>,
    ended: bool,
}

struct Scan {
    at: usize,
    quoted: bool,
    rows: usize,
    most: usize,
}

impl Scan {
    fn end(&mut self, records: &[u8], delimiter: u8, soft_limit: usize) -> Option<usize> {
        while self.at < records.len() {
            if self.quoted {
                let Some(found) = memchr::memchr(b'"', &records[self.at..]) else {
                    self.at = records.len();
                    return None;
                };
                self.at += found;
                match records.get(self.at + 1) {
                    None => return None,
                    Some(b'"') => self.at += 2,
                    Some(_) => (self.quoted, self.at) = (false, self.at + 1),
                }
                continue;
            }
            if self.at >= soft_limit {
                self.most = self.rows + 1;
            }
            let limit = if self.at < soft_limit {
                records.len().min(soft_limit)
            } else {
                records.len()
            };
            let quote = memchr::memchr(b'"', &records[self.at..limit]);
            let stop = quote.map_or(limit, |found| self.at + found);
            let plain = &records[self.at..stop];
            let newlines = memchr::memchr_iter(b'\n', plain).count();
            let left = self.most - self.rows;
            if newlines >= left {
                let last = memchr::memchr_iter(b'\n', plain).nth(left - 1)?;
                self.rows = self.most;
                return Some(self.at + last + 1);
            }
            self.rows += newlines;
            self.at = stop;
            if quote.is_some() {
                self.quoted = stop == 0
                    || records[stop - 1] == delimiter
                    || matches!(records[stop - 1], b'\n' | b'\r');
                self.at += 1;
            }
        }
        None
    }
}

impl<R: Read> Cutter<R> {
    pub(super) fn new(
        input: R,
        delimiter: u8,
        (rows, grown_rows): (usize, usize),
        header: Option<usize>,
        batch_bytes: usize,
    ) -> Self {
        Self {
            input,
            delimiter,
            rows,
            grown_rows,
            header,
            batch_bytes,
            fed: 0,
            rest: Vec::new(),
            spare: Vec::new(),
            ended: false,
        }
    }

    pub(super) fn recycle(&mut self, mut records: Vec<u8>) {
        if records.capacity() <= MOST_KEPT_BYTES {
            records.clear();
            self.spare.push(records);
        }
    }

    fn records(&mut self, rows: usize) -> std::io::Result<Option<Chunk>> {
        let mut records = self.spare.pop().unwrap_or_default();
        records.extend_from_slice(&self.rest);
        self.rest.clear();
        let mut soft_limit = self
            .batch_bytes
            .saturating_sub(std::mem::take(&mut self.fed));
        let mut scan = Scan {
            at: 0,
            quoted: false,
            rows: 0,
            most: rows,
        };
        loop {
            let ends_there = records.get(..=soft_limit);
            if ends_there.is_some_and(|within| within.ends_with(b"\r\n")) {
                soft_limit += 1;
            }
            if let Some(end) = scan.end(&records, self.delimiter, soft_limit) {
                self.rest.extend_from_slice(&records[end..]);
                records.truncate(end);
                return Ok(Some((records, scan.rows..=scan.rows)));
            }
            if self.ended {
                let rows = if records.len() <= soft_limit {
                    0..=rows
                } else {
                    scan.rows + 1..=scan.rows + 1
                };
                return Ok(Some((records, rows)));
            }
            if records.len() > LONGEST_CUT {
                return Ok(None);
            }
            records.reserve_exact(READ_BYTES);
            let read = (&mut self.input)
                .take(READ_BYTES as u64)
                .read_to_end(&mut records)?;
            self.ended = read == 0;
        }
    }

    fn cut(&mut self) -> std::io::Result<Option<Chunk>> {
        if let Some(columns) = self.header.take() {
            let Some((header, _)) = self.records(1)? else {
                return Ok(None);
            };
            let mut ends = Ends::default();
            let read = field_ends(&header, self.delimiter, false, &mut ends);
            let whole = read.is_some() && header.ends_with(b"\n");
            if !whole || ends.found().len() != columns || std::str::from_utf8(&header).is_err() {
                return Ok(None);
            }
            self.fed = header.len();
            self.recycle(header);
        }
        let chunk = self.records(self.rows)?;
        if let Some((records, rows)) = &chunk {
            if rows.start() == &self.rows {
                self.rows = self.grown_rows;
            }
            self.fed = usize::from(records.ends_with(b"\r\n"));
        }
        Ok(chunk)
    }
}

impl<R: Read> Iterator for Cutter<R> {
    type Item = Cut;

    fn next(&mut self) -> Option<Cut> {
        if self.ended && self.rest.is_empty() {
            return None;
        }
        match self.cut() {
            Ok(Some((records, _))) if records.is_empty() => None,
            Ok(Some(chunk)) => Some(Cut::Records(chunk)),
            Ok(None) | Err(_) => {
                self.ended = true;
                self.rest.clear();
                Some(Cut::Refused)
            }
        }
    }
}
