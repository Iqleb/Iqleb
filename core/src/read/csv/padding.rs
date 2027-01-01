use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::super::open_text;
use crate::format::CsvOptions;

use super::dialect::{delimited, skip_directive};

#[derive(Clone)]
pub(super) struct QuotedPadding(Arc<PaddingScan>);

pub(super) struct PaddingScan {
    columns: OnceLock<Vec<bool>>,
    path: PathBuf,
    csv: CsvOptions,
    delimiter: u8,
    directive_len: u64,
}

impl QuotedPadding {
    pub(super) fn new(path: &Path, csv: &CsvOptions, delimiter: u8, directive_len: u64) -> Self {
        Self(Arc::new(PaddingScan {
            columns: OnceLock::new(),
            path: path.to_path_buf(),
            csv: csv.clone(),
            delimiter,
            directive_len,
        }))
    }

    pub(super) fn holds(&self, column: usize) -> bool {
        let scan = &*self.0;
        scan.columns
            .get_or_init(|| {
                quoted_padded_columns(&scan.path, &scan.csv, scan.delimiter, scan.directive_len)
            })
            .get(column)
            .copied()
            .unwrap_or(false)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Scan {
    Start,
    Plain,
    Comment,
    Quoted,
    Escaped,
    Closed,
}

pub(super) struct PaddingScanner {
    state: Scan,
    column: usize,
    headed: bool,
    lead: bool,
    fresh: bool,
    real: bool,
    tail: bool,
    found: Vec<bool>,
    delimiter: u8,
    quote: u8,
    escape: Option<u8>,
    comment: Option<u8>,
}

impl PaddingScanner {
    fn step(&mut self, byte: u8) {
        self.state = match self.state {
            Scan::Comment if matches!(byte, b'\n' | b'\r') => Scan::Start,
            Scan::Comment => Scan::Comment,
            Scan::Escaped => {
                (self.real, self.tail) = (true, false);
                Scan::Quoted
            }
            Scan::Quoted if byte == self.quote => Scan::Closed,
            Scan::Quoted if Some(byte) == self.escape => Scan::Escaped,
            Scan::Quoted => {
                if matches!(byte, b' ' | b'\t') {
                    self.lead |= self.fresh;
                    self.tail = true;
                } else {
                    (self.real, self.tail) = (true, false);
                }
                self.fresh = false;
                Scan::Quoted
            }
            Scan::Closed if byte == self.quote => {
                (self.real, self.tail, self.fresh) = (true, false, false);
                Scan::Quoted
            }
            Scan::Start if byte == self.quote => {
                (self.lead, self.fresh, self.real, self.tail) = (false, true, false, false);
                Scan::Quoted
            }
            Scan::Start if self.column == 0 && self.comment == Some(byte) => Scan::Comment,
            state => self.end_or_continue(state, byte),
        };
    }

    fn end_or_continue(&mut self, state: Scan, byte: u8) -> Scan {
        let ends_record = matches!(byte, b'\n' | b'\r');
        if state == Scan::Closed
            && (byte == self.delimiter || ends_record)
            && self.headed
            && self.real
            && (self.lead || self.tail)
        {
            if self.found.len() <= self.column {
                self.found.resize(self.column + 1, false);
            }
            self.found[self.column] = true;
        }
        if byte == self.delimiter {
            self.column += 1;
            Scan::Start
        } else if ends_record {
            if state != Scan::Start || self.column > 0 {
                (self.headed, self.column) = (true, 0);
            }
            Scan::Start
        } else {
            Scan::Plain
        }
    }
}

pub(super) fn pads_a_quote(reader: &mut impl BufRead, quote: u8, delimiter: u8) -> bool {
    let pad = |byte: u8| matches!(byte, b' ' | b'\t');
    let edge = |byte: u8| byte == delimiter || matches!(byte, b'\n' | b'\r');
    let mut window = vec![b'\n'];
    loop {
        let chunk = reader.fill_buf().unwrap_or_default();
        let read = chunk.len();
        window.extend_from_slice(if read == 0 { b"\n" } else { chunk });
        reader.consume(read);
        let inner = &window[1..window.len() - 1];
        if memchr::memchr_iter(quote, inner).any(|at| {
            let (before, after) = (window[at], window[at + 2]);
            (edge(before) && pad(after)) || (pad(before) && edge(after))
        }) {
            return true;
        }
        if read == 0 {
            return false;
        }
        window.drain(..window.len() - 2);
    }
}

pub(super) fn quoted_padded_columns(
    path: &Path,
    csv: &CsvOptions,
    delimiter: u8,
    directive_len: u64,
) -> Vec<bool> {
    let open = || {
        open_text(path, delimited(path, csv))
            .and_then(|input| skip_directive(input, directive_len, path))
            .map(|input| BufReader::new(input.reader))
    };
    let quote = csv.quote.unwrap_or(b'"');
    let Ok(mut reader) = open() else {
        return Vec::new();
    };
    if !pads_a_quote(&mut reader, quote, delimiter) {
        return Vec::new();
    }
    let Ok(mut reader) = open() else {
        return Vec::new();
    };
    let mut scanner = PaddingScanner {
        state: Scan::Start,
        column: 0,
        headed: !csv.has_header,
        lead: false,
        fresh: true,
        real: false,
        tail: false,
        found: Vec::new(),
        delimiter,
        quote,
        escape: csv.escape.filter(|&escape| escape != quote),
        comment: csv.comment,
    };
    while let Ok(chunk) = reader.fill_buf() {
        if chunk.is_empty() {
            break;
        }
        chunk.iter().for_each(|&byte| scanner.step(byte));
        let read = chunk.len();
        reader.consume(read);
    }
    scanner.step(b'\n');
    scanner.found
}
