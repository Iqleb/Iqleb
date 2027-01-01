use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use image::ImageFormat;

use crate::end_supply::missing_end;

const SIGNATURE: &[u8; 4] = b"GIF8";
const HEAD_LEN: u8 = 13;
const SCREEN_PACKED: u8 = 10;
const DESCRIPTOR_LEN: u8 = 9;
const DESCRIPTOR_PACKED: u8 = 8;
const EXTENSION: u8 = 0x21;
const IMAGE: u8 = 0x2C;
const COMMENT: u8 = 0xFE;
const PLAIN_TEXT: u8 = 0x01;
const GRAPHIC_CONTROL: u8 = 0xF9;
const TRAILER: u8 = 0x3B;
const KNOWN_LABELS: [u8; 4] = [PLAIN_TEXT, GRAPHIC_CONTROL, COMMENT, 0xFF];
const TABLE_FLAG: u8 = 0x80;
const FULL_TABLE: u8 = 0x87;

pub(crate) type StrayBytes = Arc<AtomicU64>;

#[derive(Clone, Copy)]
enum Then {
    Block,
    Code,
    Len,
}

#[derive(Clone, Copy)]
enum Step {
    Head(u8),
    Block,
    Descriptor(u8),
    Label,
    Len,
    Skip(u64, Then),
    Off,
}

pub(crate) struct Lenient<R> {
    inner: R,
    format: ImageFormat,
    step: Step,
    packed: u8,
    framed: bool,
    pending: bool,
    plain: bool,
    grey: bool,
    filtered: Vec<u8>,
    given: usize,
    end: Option<Vec<u8>>,
    served: usize,
    strays: StrayBytes,
}

impl Then {
    fn step(self) -> Step {
        match self {
            Then::Block => Step::Block,
            Then::Code => Step::Skip(1, Then::Len),
            Then::Len => Step::Len,
        }
    }
}

impl Step {
    fn skip(count: u64, then: Then) -> Step {
        if count == 0 {
            then.step()
        } else {
            Step::Skip(count, then)
        }
    }
}

fn table_len(packed: u8) -> u64 {
    if packed & 0x80 == 0 {
        0
    } else {
        3 << ((packed & 7) + 1)
    }
}

impl<R> Lenient<R> {
    pub(crate) fn new(inner: R, format: ImageFormat) -> Self {
        Lenient {
            inner,
            format,
            step: Self::start(format),
            packed: 0,
            framed: false,
            pending: false,
            plain: false,
            grey: false,
            filtered: Vec::new(),
            given: 0,
            end: None,
            served: 0,
            strays: StrayBytes::default(),
        }
    }

    pub(crate) fn strays(&self) -> StrayBytes {
        Arc::clone(&self.strays)
    }

    fn start(format: ImageFormat) -> Step {
        if format == ImageFormat::Gif {
            Step::Head(0)
        } else {
            Step::Off
        }
    }

    fn head(&mut self, at: u8, byte: u8) -> Step {
        let expected = match at {
            0..=3 => byte == SIGNATURE[at as usize],
            4 => byte == b'7' || byte == b'9',
            5 => byte == b'a',
            _ => true,
        };
        if !expected {
            return Step::Off;
        }
        if at == SCREEN_PACKED {
            self.packed = byte;
            self.grey = byte & TABLE_FLAG == 0;
            if self.grey {
                self.filtered.pop();
                self.filtered.push(byte | FULL_TABLE);
            }
        }
        if at + 1 == HEAD_LEN && self.grey {
            self.filtered
                .extend((0..=u8::MAX).flat_map(|level| [level; 3]));
        }
        if at + 1 < HEAD_LEN {
            Step::Head(at + 1)
        } else {
            Step::skip(table_len(self.packed), Then::Block)
        }
    }

    fn descriptor(&mut self, at: u8, byte: u8) -> Step {
        if at == DESCRIPTOR_PACKED {
            self.packed = byte;
        }
        if at + 1 < DESCRIPTOR_LEN {
            Step::Descriptor(at + 1)
        } else {
            Step::skip(table_len(self.packed), Then::Code)
        }
    }

    fn scan(&mut self, input: &[u8]) {
        let mut i = 0;
        while i < input.len() {
            if let Step::Skip(count, then) = self.step {
                let run = count.min((input.len() - i) as u64);
                self.filtered.extend_from_slice(&input[i..i + run as usize]);
                i += run as usize;
                self.step = Step::skip(count - run, then);
                continue;
            }
            if matches!(self.step, Step::Off) {
                self.filtered.extend_from_slice(&input[i..]);
                return;
            }
            let byte = input[i];
            self.filtered.push(byte);
            self.step = match self.step {
                Step::Head(at) => self.head(at, byte),
                Step::Block => match byte {
                    EXTENSION => Step::Label,
                    IMAGE => {
                        self.framed = true;
                        self.pending = false;
                        Step::Descriptor(0)
                    }
                    TRAILER => Step::Off,
                    _ => {
                        self.filtered.pop();
                        self.strays.fetch_add(1, Ordering::Relaxed);
                        Step::Block
                    }
                },
                Step::Descriptor(at) => self.descriptor(at, byte),
                Step::Label => {
                    self.pending |= byte == GRAPHIC_CONTROL;
                    self.plain = byte == PLAIN_TEXT;
                    if !KNOWN_LABELS.contains(&byte) {
                        self.filtered.pop();
                        self.filtered.push(COMMENT);
                    }
                    Step::Len
                }
                Step::Len if byte == 0 => {
                    if self.plain {
                        self.pending = false;
                    }
                    Step::Block
                }
                Step::Len => Step::Skip(u64::from(byte), Then::Len),
                Step::Skip(..) | Step::Off => return,
            };
            i += 1;
        }
    }
}

impl<R: Read + Seek> Lenient<R> {
    fn supply_end(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.end.is_none() {
            let at = self.inner.stream_position()?;
            let mut end = missing_end(&mut self.inner, self.format)?;
            if matches!(self.step, Step::Block) && self.framed && !self.pending {
                end = vec![TRAILER];
            }
            self.inner.seek(SeekFrom::Start(at))?;
            self.end = Some(end);
        }
        let end = self.end.as_deref().unwrap_or_default();
        let count = buf.len().min(end.len() - self.served);
        buf[..count].copy_from_slice(&end[self.served..self.served + count]);
        self.served += count;
        Ok(count)
    }
}

impl<R: Read + Seek> Read for Lenient<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.given < self.filtered.len() {
                let count = buf.len().min(self.filtered.len() - self.given);
                buf[..count].copy_from_slice(&self.filtered[self.given..self.given + count]);
                self.given += count;
                return Ok(count);
            }
            self.filtered.clear();
            self.given = 0;
            let read = self.inner.read(buf)?;
            if read == 0 {
                return self.supply_end(buf);
            }
            if matches!(self.step, Step::Off) {
                return Ok(read);
            }
            self.scan(&buf[..read]);
        }
    }
}

impl<R: Seek> Seek for Lenient<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let at = self.inner.seek(pos)?;
        if pos != SeekFrom::Current(0) {
            self.served = 0;
            self.filtered.clear();
            self.given = 0;
            self.step = if at == 0 {
                self.strays.store(0, Ordering::Relaxed);
                Self::start(self.format)
            } else {
                Step::Off
            };
        }
        Ok(at)
    }
}

#[cfg(test)]
mod tests;
