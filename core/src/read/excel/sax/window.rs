use std::io::{self, BufRead};

use quick_xml::events::Event;
use quick_xml::Reader;

use super::super::element_depth::ElementDepth;
use super::errors::xml_error;
use crate::{Detail, IqlebError};

pub(super) struct CellWindow<R> {
    inner: R,
    consumed: u64,
    budget: u64,
    exhausted: bool,
    pub(super) depth: ElementDepth,
}

impl<R: BufRead> CellWindow<R> {
    pub(super) fn new(inner: R, budget: u64, part: &str) -> Self {
        CellWindow {
            inner,
            consumed: 0,
            budget,
            exhausted: false,
            depth: ElementDepth::new(part),
        }
    }

    pub(super) fn restart(&mut self) {
        self.consumed = 0;
    }
}

impl<R: BufRead> io::Read for CellWindow<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let taken = {
            let available = self.fill_buf()?;
            let taken = available.len().min(out.len());
            out[..taken].copy_from_slice(&available[..taken]);
            taken
        };
        self.consume(taken);
        Ok(taken)
    }
}

impl<R: BufRead> BufRead for CellWindow<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.consumed > self.budget {
            self.exhausted = true;
            return Err(io::Error::other("sheet XML window budget exhausted"));
        }
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.consumed = self.consumed.saturating_add(amount as u64);
        self.inner.consume(amount);
    }
}

pub(super) fn read_event<'b, R: BufRead>(
    xml: &mut Reader<CellWindow<R>>,
    buf: &'b mut Vec<u8>,
) -> Result<Event<'b>, IqlebError> {
    match xml.read_event_into(buf) {
        Ok(event) => {
            let window = xml.get_mut();
            if window.consumed > window.budget {
                return Err(window_exceeded(window.budget));
            }
            match event {
                Event::Start(_) => window.depth.open()?,
                Event::End(_) => window.depth.close(),
                _ => {}
            }
            Ok(event)
        }
        Err(error) => Err(window_error(xml, error)),
    }
}

pub(super) fn window_exceeded(budget: u64) -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::workbook_over_limit(format!(
            "one sheet cell exceeds the limit of {budget} bytes of XML"
        )),
    }
}

pub(super) fn window_error<R: BufRead>(
    xml: &Reader<CellWindow<R>>,
    error: quick_xml::Error,
) -> IqlebError {
    let window = xml.get_ref();
    if window.exhausted {
        window_exceeded(window.budget)
    } else {
        xml_error(error)
    }
}
