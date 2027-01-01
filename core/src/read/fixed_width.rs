use std::io::{self, BufRead, Read};
use std::sync::Arc;

use crate::format::FixedWidths;

const OUT_CHUNK: usize = 64 * 1024;

pub(super) struct FixedWidthRecords<R> {
    inner: R,
    layout: Arc<FixedWidths>,
    line_cap: usize,
    line: Vec<u8>,
    out: Vec<u8>,
    pos: usize,
    ended: bool,
}

impl<R: BufRead> FixedWidthRecords<R> {
    pub(super) fn new(inner: R, layout: Arc<FixedWidths>) -> Self {
        let line_cap = layout.line_chars().saturating_mul(4);
        Self {
            inner,
            layout,
            line_cap,
            line: Vec::new(),
            out: Vec::new(),
            pos: 0,
            ended: false,
        }
    }

    fn next_line(&mut self) -> io::Result<Option<bool>> {
        self.line.clear();
        let mut seen = false;
        loop {
            let buf = self.inner.fill_buf()?;
            if buf.is_empty() {
                return Ok(seen.then_some(false));
            }
            seen = true;
            let (take, found) = match buf.iter().position(|&b| b == b'\n') {
                Some(at) => (at + 1, true),
                None => (buf.len(), false),
            };
            let room = self.line_cap.saturating_sub(self.line.len());
            let content = take - usize::from(found);
            self.line.extend_from_slice(&buf[..content.min(room)]);
            self.inner.consume(take);
            if found {
                return Ok(Some(true));
            }
        }
    }

    fn emit_record(&mut self, terminated: bool) {
        let mut line: &[u8] = &self.line;
        if terminated && line.last() == Some(&b'\r') {
            line = &line[..line.len() - 1];
        }
        let record_start = self.out.len();
        let mut cursor = 0usize;
        let mut chars = 0usize;
        let columns = self.layout.columns();
        for (index, &(start, width)) in columns.iter().enumerate() {
            cursor = advance(line, cursor, start - chars);
            let from = cursor;
            cursor = advance(line, cursor, width);
            chars = start + width;
            if index > 0 {
                self.out.push(b',');
            }
            write_cell(&mut self.out, trim_padding(&line[from..cursor]));
        }
        if columns.len() == 1 && self.out.len() == record_start {
            self.out.extend_from_slice(b"\"\"");
        }
        self.out.push(b'\n');
    }
}

fn advance(line: &[u8], mut at: usize, chars: usize) -> usize {
    for _ in 0..chars {
        if at >= line.len() {
            break;
        }
        at += 1;
        while at < line.len() && line[at] & 0xC0 == 0x80 {
            at += 1;
        }
    }
    at
}

fn trim_padding(cell: &[u8]) -> &[u8] {
    let start = cell.iter().position(|&b| b != b' ').unwrap_or(cell.len());
    let end = cell
        .iter()
        .rposition(|&b| b != b' ')
        .map_or(start, |e| e + 1);
    &cell[start..end]
}

fn write_cell(out: &mut Vec<u8>, cell: &[u8]) {
    if cell
        .iter()
        .any(|b| matches!(b, b'"' | b',' | b'\r' | b'\n'))
    {
        out.push(b'"');
        for &b in cell {
            if b == b'"' {
                out.push(b'"');
            }
            out.push(b);
        }
        out.push(b'"');
    } else {
        out.extend_from_slice(cell);
    }
}

impl<R: BufRead> Read for FixedWidthRecords<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        while self.pos >= self.out.len() && !self.ended {
            self.out.clear();
            self.pos = 0;
            while self.out.len() < OUT_CHUNK {
                match self.next_line()? {
                    Some(terminated) => self.emit_record(terminated),
                    None => {
                        self.ended = true;
                        break;
                    }
                }
            }
        }
        let n = buf.len().min(self.out.len() - self.pos);
        buf[..n].copy_from_slice(&self.out[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}
