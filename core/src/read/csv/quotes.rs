use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::convert::admission::{too_large, MAX_BATCH_BYTES};

use crate::format::{CsvOptions, InputFormat};
use crate::{Detail, IqlebError, Ours};

pub(super) type Unbalanced = (usize, Option<usize>);

#[derive(Clone, Default)]
pub(super) struct QuoteTrip(
    pub(super) Arc<OnceLock<Unbalanced>>,
    Arc<OnceLock<usize>>,
    usize,
);

impl QuoteTrip {
    pub(super) fn after_directive(len: u64) -> Self {
        Self(Arc::default(), Arc::default(), usize::from(len > 0))
    }

    pub(super) fn promote(
        &self,
        path: &Path,
        format: InputFormat,
        start: u64,
        err: IqlebError,
    ) -> IqlebError {
        if let Some(&bytes) = self.1.get() {
            return too_large(path, "a delimited-text record", bytes, MAX_BATCH_BYTES);
        }
        let Some(&(line, closing_line)) = self.0.get() else {
            return err;
        };
        let before = match lines_before(path, start) {
            Ok(before) => before + self.2,
            Err(e) => return IqlebError::io(path, e),
        };
        let line = line + before;
        IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name(format.label()),
            detail: Detail::ours(match closing_line {
                None => Ours::QuotedFieldNotClosed { line },
                Some(closing_line) => Ours::TextAfterClosingQuote {
                    line,
                    closing_line: closing_line + before,
                },
            }),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Quoting {
    Outside,
    Comment,
    Quoted,
    Escaped,
    Closed,
}

#[cfg(test)]
thread_local! {
    pub(super) static RECORD_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_BATCH_BYTES) };
}

pub(super) fn record_limit() -> usize {
    #[cfg(test)]
    {
        RECORD_LIMIT.get()
    }
    #[cfg(not(test))]
    {
        MAX_BATCH_BYTES
    }
}

pub(super) struct QuoteCheck<R> {
    inner: R,
    limit: usize,
    record: usize,
    lenient: bool,
    quote: u8,
    delimiter: u8,
    escape: u8,
    comment: u8,
    state: Quoting,
    prev: u8,
    line: usize,
    opened: usize,
    trip: QuoteTrip,
}

impl<R> QuoteCheck<R> {
    pub(super) fn new(inner: R, csv: &CsvOptions, delimiter: u8, trip: &QuoteTrip) -> Self {
        let quote = csv.quote.unwrap_or(b'"');
        Self {
            inner,
            limit: record_limit(),
            record: 0,
            lenient: false,
            quote,
            delimiter,
            escape: csv.escape.unwrap_or(quote),
            comment: csv.comment.unwrap_or(quote),
            state: Quoting::Outside,
            prev: b'\n',
            line: 1,
            opened: 1,
            trip: trip.clone(),
        }
    }

    pub(super) fn lenient(mut self, lenient: bool) -> Self {
        self.lenient = lenient;
        self
    }

    fn scan(&mut self, buf: &mut [u8]) -> Result<(), Unbalanced> {
        let (mut at, mut counted, mut boundary) = (0, 0, None);
        while at < buf.len() {
            let rest = &buf[at..];
            match self.state {
                Quoting::Outside => {
                    let Some(found) = memchr::memchr2(self.quote, self.comment, rest) else {
                        boundary = memchr::memrchr2(b'\n', b'\r', rest)
                            .map_or(boundary, |last| Some(at + last + 1));
                        break;
                    };
                    let hit = at + found;
                    boundary = memchr::memrchr2(b'\n', b'\r', &rest[..found])
                        .map_or(boundary, |last| Some(at + last + 1));
                    let prev = if hit == 0 { self.prev } else { buf[hit - 1] };
                    let record_start = prev == b'\n' || prev == b'\r';
                    if buf[hit] != self.quote {
                        if record_start {
                            self.state = Quoting::Comment;
                        }
                    } else if record_start || prev == self.delimiter {
                        self.line += newlines(&buf[counted..hit]);
                        counted = hit;
                        self.opened = self.line;
                        self.state = Quoting::Quoted;
                    }
                    at = hit + 1;
                }
                Quoting::Comment => match memchr::memchr2(b'\n', b'\r', rest) {
                    Some(found) => {
                        let hit = at + found;
                        boundary = Some(hit + 1);
                        if buf[hit] == b'\n' {
                            self.state = Quoting::Outside;
                        } else if buf.get(hit + 1) != Some(&b'\n') {
                            buf[hit] = b'\n';
                            self.state = Quoting::Outside;
                        }
                        at = hit + 1;
                    }
                    None => break,
                },
                Quoting::Quoted => match memchr::memchr2(self.quote, self.escape, rest) {
                    Some(found) if rest[found] == self.quote => {
                        self.state = Quoting::Closed;
                        at += found + 1;
                    }
                    Some(found) => {
                        self.state = Quoting::Escaped;
                        at += found + 1;
                    }
                    None => break,
                },
                Quoting::Escaped => {
                    self.state = Quoting::Quoted;
                    at += 1;
                }
                Quoting::Closed => match rest[0] {
                    byte if byte == self.quote => {
                        self.state = Quoting::Quoted;
                        at += 1;
                    }
                    byte if byte == self.delimiter || byte == b'\n' || byte == b'\r' => {
                        self.state = Quoting::Outside;
                    }
                    _ if self.lenient => self.state = Quoting::Outside,
                    _ => {
                        self.line += newlines(&buf[counted..at]);
                        return Err((self.opened, Some(self.line)));
                    }
                },
            }
        }
        self.line += newlines(&buf[counted..]);
        self.prev = buf[buf.len() - 1];
        self.record = boundary.map_or(self.record + buf.len(), |end| buf.len() - end);
        Ok(())
    }
}

impl<R: Read> Read for QuoteCheck<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut read = self.inner.read(buf)?;
        if read == 0 && matches!(self.state, Quoting::Comment) && !buf.is_empty() {
            buf[0] = b'\n';
            read = 1;
            self.state = Quoting::Outside;
        }
        let verdict = match (read, self.state) {
            (0, Quoting::Quoted | Quoting::Escaped) if !self.lenient => Err((self.opened, None)),
            (0, _) => Ok(()),
            _ => self.scan(&mut buf[..read]),
        };
        match verdict {
            Ok(()) if self.record > self.limit => {
                let _ = self.trip.1.set(self.record);
                Err(std::io::ErrorKind::InvalidData.into())
            }
            Ok(()) => Ok(read),
            Err(unbalanced) => {
                let _ = self.trip.0.set(unbalanced);
                Err(std::io::ErrorKind::InvalidData.into())
            }
        }
    }
}

pub(super) fn newlines(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&byte| byte == b'\n').count()
}

pub(super) fn lines_before(path: &Path, offset: u64) -> std::io::Result<usize> {
    let mut prefix = BufReader::new(std::fs::File::open(path)?.take(offset));
    let mut lines = 0;
    loop {
        let buf = prefix.fill_buf()?;
        if buf.is_empty() {
            return Ok(lines);
        }
        lines += newlines(buf);
        let read = buf.len();
        prefix.consume(read);
    }
}
