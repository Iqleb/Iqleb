use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Read};
use std::rc::Rc;

use quick_xml::events::Event;
use quick_xml::{NsReader, Reader};

use super::ods::{
    has_no_value, is_foreign, is_markup_whitespace, remember_odf_prefixes, renamed_tag,
    resolved_name, written_name, Resolved, MAX_BINDINGS_IN_SCOPE, ODF_NAMESPACES,
};

const CHUNK: usize = 1 << 14;
const READ_BUFFER: usize = 1 << 16;
const HELD_LIMIT: usize = 1 << 20;
const TEXT_TYPE: &[u8] = b" office:value-type=\"string\"";

pub(crate) enum Stop {
    Over,
    Growth { input: u64, cap: u64 },
    Utf8(String),
    Input(String),
    Rewrite,
}

pub(crate) type Status = Rc<RefCell<Option<Stop>>>;

pub(crate) fn halt(status: &Status, stop: Stop) -> io::Error {
    status.borrow_mut().get_or_insert(stop);
    io::Error::other("the ods part stream stopped")
}

pub(crate) fn stopped(status: &Status) -> Option<Stop> {
    status.borrow_mut().take()
}

pub(crate) struct Bounded<R> {
    inner: R,
    left: u64,
    status: Status,
}

impl<R> Bounded<R> {
    pub(crate) fn new(inner: R, ceiling: u64, status: Status) -> Self {
        Self {
            inner,
            left: ceiling,
            status,
        }
    }
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let most = self.left.saturating_add(1).min(out.len() as u64) as usize;
        let read = self
            .inner
            .read(&mut out[..most])
            .map_err(|error| halt(&self.status, Stop::Input(error.to_string())))?;
        self.left = self
            .left
            .checked_sub(read as u64)
            .ok_or_else(|| halt(&self.status, Stop::Over))?;
        Ok(read)
    }
}

pub(crate) fn buffered<R: Read>(inner: R) -> BufReader<R> {
    BufReader::with_capacity(READ_BUFFER, inner)
}

pub(crate) struct Checked<R> {
    inner: R,
    carry: Vec<u8>,
    offset: u64,
    status: Status,
}

impl<R> Checked<R> {
    pub(crate) fn new(inner: R, status: Status) -> Self {
        Self {
            inner,
            carry: Vec::new(),
            offset: 0,
            status,
        }
    }
}

fn feed(carry: &mut Vec<u8>, offset: &mut u64, chunk: &[u8]) -> Result<(), String> {
    let joined;
    let data = if carry.is_empty() {
        chunk
    } else {
        joined = [&carry[..], chunk].concat();
        &joined[..]
    };
    let from = *offset - carry.len() as u64;
    match std::str::from_utf8(data) {
        Ok(_) => carry.clear(),
        Err(error) => match error.error_len() {
            Some(length) => {
                return Err(format!(
                    "invalid utf-8 sequence of {length} bytes from index {}",
                    from + error.valid_up_to() as u64
                ));
            }
            None => *carry = data[error.valid_up_to()..].to_vec(),
        },
    }
    *offset += chunk.len() as u64;
    Ok(())
}

impl<R: BufRead> Read for Checked<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let taken = self.fill_buf()?.read(out)?;
        self.consume(taken);
        Ok(taken)
    }
}

impl<R: BufRead> BufRead for Checked<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.status.borrow().is_some() {
            return Err(io::Error::other("the ods part stream stopped"));
        }
        let available = self.inner.fill_buf()?;
        if available.is_empty() && !self.carry.is_empty() {
            return Err(halt(
                &self.status,
                Stop::Utf8(format!(
                    "incomplete utf-8 byte sequence from index {}",
                    self.offset - self.carry.len() as u64
                )),
            ));
        }
        Ok(available)
    }

    fn consume(&mut self, amount: usize) {
        if let Ok(available) = self.inner.fill_buf() {
            let chunk = &available[..amount.min(available.len())];
            if let Err(message) = feed(&mut self.carry, &mut self.offset, chunk) {
                halt(&self.status, Stop::Utf8(message));
            }
        }
        self.inner.consume(amount);
    }
}

fn is_cell(name: &[u8]) -> bool {
    matches!(name, b"table:table-cell" | b"table:covered-table-cell")
}

struct Tee<R> {
    inner: R,
    window: Vec<u8>,
    base: u64,
}

impl<R: BufRead> Tee<R> {
    fn consumed(&self) -> u64 {
        self.base + self.window.len() as u64
    }

    fn slice(&self, from: u64, to: u64) -> &[u8] {
        &self.window[(from - self.base) as usize..(to - self.base) as usize]
    }

    fn release(&mut self, upto: u64) {
        self.window.drain(..(upto - self.base) as usize);
        self.base = upto;
    }
}

impl<R: BufRead> Read for Tee<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let taken = self.fill_buf()?.read(out)?;
        self.consume(taken);
        Ok(taken)
    }
}

impl<R: BufRead> BufRead for Tee<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        if let Ok(available) = self.inner.fill_buf() {
            self.window
                .extend_from_slice(&available[..amount.min(available.len())]);
        }
        self.inner.consume(amount);
    }
}

enum Parser<R> {
    Ns(NsReader<Tee<R>>),
    Plain(Reader<Tee<R>>),
}

impl<R: BufRead> Parser<R> {
    fn tee(&self) -> &Tee<R> {
        match self {
            Parser::Ns(xml) => xml.get_ref(),
            Parser::Plain(xml) => xml.get_ref(),
        }
    }

    fn tee_mut(&mut self) -> &mut Tee<R> {
        match self {
            Parser::Ns(xml) => xml.get_mut(),
            Parser::Plain(xml) => xml.get_mut(),
        }
    }

    fn read<'b>(&mut self, buf: &'b mut Vec<u8>) -> Option<Event<'b>> {
        match self {
            Parser::Ns(xml) => xml.read_event_into(buf).ok(),
            Parser::Plain(xml) => xml.read_event_into(buf).ok(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Rename,
    RenameAndStrip,
    StripOnly,
}

pub(crate) struct Rewriter<R: Read> {
    parser: Parser<BufReader<R>>,
    mode: Mode,
    status: Status,
    buf: Vec<u8>,
    pub(crate) out: Vec<u8>,
    pos: usize,
    input: u64,
    cap: u64,
    produced: u64,
    copied: u64,
    dropped: usize,
    paragraphs: usize,
    scopes: Vec<usize>,
    in_scope: usize,
    odf: HashSet<String>,
    pub(crate) renamed: bool,
    pub(crate) stripped: bool,
    held: Option<usize>,
    aside: usize,
    done: bool,
}

impl<R: Read> Rewriter<R> {
    pub(crate) fn new(input: R, mode: Mode, size: u64, cap: u64, status: Status) -> Self {
        let tee = Tee {
            inner: buffered(input),
            window: Vec::new(),
            base: 0,
        };
        let parser = if mode == Mode::StripOnly {
            Parser::Plain(Reader::from_reader(tee))
        } else {
            let mut xml = NsReader::from_reader(tee);
            xml.resolver_mut()
                .set_max_namespace_bindings(MAX_BINDINGS_IN_SCOPE + 1);
            Parser::Ns(xml)
        };
        Self {
            parser,
            mode,
            status,
            buf: Vec::new(),
            out: Vec::new(),
            pos: 0,
            input: size,
            cap,
            produced: 0,
            copied: 0,
            dropped: 0,
            paragraphs: 0,
            scopes: Vec::new(),
            in_scope: 0,
            odf: ODF_NAMESPACES
                .iter()
                .map(|(_, prefix)| (*prefix).to_owned())
                .collect(),
            renamed: false,
            stripped: false,
            held: None,
            aside: 0,
            done: false,
        }
    }

    pub(crate) fn changed(&self) -> bool {
        self.renamed || self.stripped
    }

    pub(crate) fn probe(&mut self) -> io::Result<()> {
        while !self.done && !self.changed() {
            if self.held.is_none() {
                self.out.clear();
            }
            self.step()?;
        }
        Ok(())
    }

    fn fail(&mut self) -> io::Error {
        self.done = true;
        halt(&self.status, Stop::Rewrite)
    }

    fn grow(&mut self, length: u64) -> io::Result<()> {
        self.produced = self.produced.saturating_add(length);
        if self.input.saturating_add(self.produced) > self.cap {
            self.done = true;
            return Err(halt(
                &self.status,
                Stop::Growth {
                    input: self.input,
                    cap: self.cap,
                },
            ));
        }
        Ok(())
    }

    fn emit(&mut self, from: u64, to: u64) -> io::Result<()> {
        self.grow(to - from)?;
        let bytes = self.parser.tee().slice(from, to);
        self.out.extend_from_slice(bytes);
        Ok(())
    }

    fn emit_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.grow(bytes.len() as u64)?;
        self.out.extend_from_slice(bytes);
        Ok(())
    }

    fn opens_untyped_cell(&mut self, event: &Event, replacement: &Option<Vec<u8>>) -> bool {
        let Parser::Ns(xml) = &self.parser else {
            return false;
        };
        match event {
            Event::Start(tag) if self.dropped == 0 => {
                let name = tag.name();
                let name = written_name(replacement, name.as_ref(), 1);
                if self.aside > 0 {
                    self.aside += 1;
                } else if is_cell(name) {
                    return has_no_value(xml.resolver(), tag, &self.odf);
                } else if name == b"office:annotation" || name.starts_with(b"draw:") {
                    self.aside = usize::from(self.held.is_some());
                }
            }
            Event::End(tag) => {
                let name = tag.name();
                if self.aside > 0 {
                    self.aside -= 1;
                } else if is_cell(written_name(replacement, name.as_ref(), 2)) {
                    self.held = None;
                }
            }
            _ => {}
        }
        false
    }

    fn type_held_cell(&mut self) -> io::Result<()> {
        if let Some(at) = self.held.take() {
            self.grow(TEXT_TYPE.len() as u64)?;
            self.out.splice(at..at, TEXT_TYPE.iter().copied());
            self.renamed = true;
        }
        Ok(())
    }

    fn holds_text(&self, event: &Event, replacement: &Option<Vec<u8>>) -> bool {
        self.aside == 0
            && self.paragraphs > 0
            && match event {
                Event::Text(text) => !is_markup_whitespace(text.as_bytes()),
                Event::CData(text) => !text.is_empty(),
                Event::GeneralRef(_) => true,
                Event::Start(tag) | Event::Empty(tag) => matches!(
                    written_name(replacement, tag.name().as_ref(), 1),
                    b"text:s" | b"text:tab" | b"text:line-break"
                ),
                _ => false,
            }
    }

    fn step(&mut self) -> io::Result<()> {
        let start = self.parser.tee().consumed();
        let mut buf = std::mem::take(&mut self.buf);
        buf.clear();
        let result = self.event(&mut buf, start);
        self.buf = buf;
        let copied = self.copied;
        self.parser.tee_mut().release(copied);
        result
    }

    fn event(&mut self, buf: &mut Vec<u8>, start: u64) -> io::Result<()> {
        let Some(event) = self.parser.read(buf) else {
            return Err(self.fail());
        };
        let end = self.parser.tee().consumed();
        let namespaced = matches!(self.parser, Parser::Ns(_));
        if namespaced {
            match &event {
                Event::Start(tag) => {
                    let declared = remember_odf_prefixes(tag, &mut self.odf);
                    self.in_scope += declared;
                    self.scopes.push(declared);
                }
                Event::Empty(tag) => {
                    remember_odf_prefixes(tag, &mut self.odf);
                }
                Event::End(_) => match self.scopes.pop() {
                    Some(declared) => self.in_scope -= declared,
                    None => return Err(self.fail()),
                },
                _ => {}
            }
            if self.in_scope > MAX_BINDINGS_IN_SCOPE {
                return Err(self.fail());
            }
        }
        if self.dropped > 0 {
            match event {
                Event::Start(_) => self.dropped += 1,
                Event::End(_) => self.dropped -= 1,
                Event::Eof => return Err(self.fail()),
                _ => {}
            }
            self.copied = end;
            return Ok(());
        }
        let (from, copied) = (self.copied, start);
        self.emit(from, copied)?;
        self.copied = copied;
        let replacement = match (&event, &self.parser) {
            (Event::Eof, _) => {
                self.done = true;
                self.held = None;
                return Ok(());
            }
            (Event::Start(tag) | Event::Empty(tag), Parser::Ns(xml))
                if is_foreign(xml.resolver(), tag.name(), &self.odf) =>
            {
                self.dropped = usize::from(matches!(event, Event::Start(_)));
                Some(Vec::new())
            }
            (Event::Start(tag), Parser::Ns(xml)) => renamed_tag(xml.resolver(), tag, &self.odf)
                .map(|bytes| [b"<", &bytes[..], b">"].concat()),
            (Event::Empty(tag), Parser::Ns(xml)) => renamed_tag(xml.resolver(), tag, &self.odf)
                .map(|bytes| [b"<", &bytes[..], b"/>"].concat()),
            (Event::End(tag), Parser::Ns(xml)) => {
                match resolved_name(
                    xml.resolver().resolve_element(tag.name()).0,
                    tag.name(),
                    &self.odf,
                ) {
                    Resolved::Renamed(name) => Some([b"</", name.as_bytes(), b">"].concat()),
                    _ => None,
                }
            }
            _ => None,
        };
        let untyped = self.opens_untyped_cell(&event, &replacement);
        if self.holds_text(&event, &replacement) {
            self.type_held_cell()?;
        }
        match &event {
            Event::Start(tag)
                if written_name(&replacement, tag.name().as_ref(), 1) == b"text:p" =>
            {
                self.paragraphs += 1;
            }
            Event::End(tag) if written_name(&replacement, tag.name().as_ref(), 2) == b"text:p" => {
                self.paragraphs = self.paragraphs.saturating_sub(1);
            }
            Event::Text(text)
                if self.mode != Mode::Rename
                    && self.paragraphs < 1
                    && is_markup_whitespace(text.as_bytes()) =>
            {
                self.copied = end;
                self.stripped = true;
            }
            _ => {}
        }
        if let Some(bytes) = replacement {
            self.emit_bytes(&bytes)?;
            self.copied = end;
            self.renamed = true;
        }
        if untyped {
            self.emit(self.copied, end)?;
            self.copied = end;
            self.held = Some(self.out.len() - 1);
        }
        if self.held.is_some_and(|at| self.out.len() - at > HELD_LIMIT) {
            self.type_held_cell()?;
        }
        Ok(())
    }

    fn ready(&self) -> usize {
        self.held.unwrap_or(self.out.len())
    }
}

impl<R: Read> Read for Rewriter<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let taken = self.fill_buf()?.read(out)?;
        self.consume(taken);
        Ok(taken)
    }
}

impl<R: Read> BufRead for Rewriter<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.pos >= self.out.len() {
            self.out.clear();
            self.pos = 0;
        } else if self.pos >= CHUNK.max(self.out.len() / 2) {
            self.out.drain(..self.pos);
            self.held = self.held.map(|at| at - self.pos);
            self.pos = 0;
        }
        while self.ready() - self.pos < CHUNK && !self.done {
            self.step()?;
        }
        Ok(&self.out[self.pos..self.ready()])
    }

    fn consume(&mut self, amount: usize) {
        self.pos += amount;
    }
}
