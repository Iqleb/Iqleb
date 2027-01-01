use std::io::Read;

use super::input::{Fault, Input, MAX_DECODE_DEPTH};
use super::values::{float, key, micros, text, unique, unsigned};
use super::Records;
use crate::read::json::tree::{Json, Record};

enum Mode {
    Start,
    Array(u64),
    Stream,
    Done,
}

pub(super) struct MessagePack<R> {
    input: Input<R>,
    mode: Mode,
}

impl<R: Read> MessagePack<R> {
    pub(super) fn new(input: Input<R>) -> Self {
        Self {
            input,
            mode: Mode::Start,
        }
    }

    fn start(&mut self) -> Result<(), Fault> {
        self.mode = match self.input.peek()? {
            None => Mode::Done,
            Some(first @ (0x90..=0x9f | 0xdc | 0xdd)) => {
                self.input.byte()?;
                Mode::Array(self.length(first, 0x90, 0xdc)?)
            }
            Some(0x80..=0x8f | 0xde | 0xdf) => Mode::Stream,
            Some(_) => {
                return Err(Fault::bad(
                    "expected an array of maps or a stream of maps at the start of the file",
                ))
            }
        };
        if let Mode::Array(count) = self.mode {
            if count > self.input.remaining() {
                return Err(Fault::bad(format!(
                    "the array declares {count} elements but the file is shorter"
                )));
            }
        }
        Ok(())
    }

    fn length(&mut self, marker: u8, fix: u8, wide: u8) -> Result<u64, Fault> {
        Ok(if marker >= wide {
            if marker == wide {
                u64::from(u16::from_be_bytes(self.input.take_array()?))
            } else {
                u64::from(u32::from_be_bytes(self.input.take_array()?))
            }
        } else {
            u64::from(marker - fix)
        })
    }

    fn record(&mut self) -> Result<Record, Fault> {
        self.input.begin_record();
        let marker = self.input.byte()?;
        match marker {
            0x80..=0x8f | 0xde | 0xdf => {
                let count = self.length(marker, 0x80, 0xde)?;
                self.map(count, 1)
            }
            _ => Err(Fault::bad("a record is not a map")),
        }
    }

    fn map(&mut self, count: u64, depth: u32) -> Result<Record, Fault> {
        if depth > MAX_DECODE_DEPTH {
            return Err(Fault::bad("values nest deeper than the supported depth"));
        }
        if count.saturating_mul(2) > self.input.remaining() {
            return Err(Fault::bad(format!(
                "a map declares {count} entries but the file is shorter"
            )));
        }
        let mut entries = Vec::new();
        for _ in 0..count {
            let name = key(self.value(depth)?)?;
            entries.push((name, self.value(depth)?));
        }
        unique(entries)
    }

    fn array(&mut self, count: u64, depth: u32) -> Result<Json, Fault> {
        if depth > MAX_DECODE_DEPTH {
            return Err(Fault::bad("values nest deeper than the supported depth"));
        }
        if count > self.input.remaining() {
            return Err(Fault::bad(format!(
                "an array declares {count} elements but the file is shorter"
            )));
        }
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(self.value(depth)?);
        }
        Ok(Json::Array(items))
    }

    fn sized(&mut self, width: u8) -> Result<u64, Fault> {
        Ok(match width {
            1 => u64::from(self.input.byte()?),
            2 => u64::from(u16::from_be_bytes(self.input.take_array()?)),
            _ => u64::from(u32::from_be_bytes(self.input.take_array()?)),
        })
    }

    fn extension(&mut self, count: u64) -> Result<Json, Fault> {
        let kind = self.input.byte()? as i8;
        if kind != -1 {
            return Err(Fault::bad(format!(
                "extension type {kind} is not supported; only the timestamp extension (-1) is"
            )));
        }
        let data = self.input.take(count)?;
        let (seconds, nanos) = match data.len() {
            4 => (
                i64::from(u32::from_be_bytes(
                    data[..4].try_into().expect("four bytes"),
                )),
                0,
            ),
            8 => {
                let packed = u64::from_be_bytes(data[..8].try_into().expect("eight bytes"));
                ((packed & ((1 << 34) - 1)) as i64, (packed >> 34) as u32)
            }
            12 => (
                i64::from_be_bytes(data[4..12].try_into().expect("eight bytes")),
                u32::from_be_bytes(data[..4].try_into().expect("four bytes")),
            ),
            other => {
                return Err(Fault::bad(format!(
                    "a timestamp extension holds {other} bytes instead of 4, 8 or 12"
                )))
            }
        };
        if nanos >= 1_000_000_000 {
            return Err(Fault::bad(
                "a timestamp has a nanosecond field of 10^9 or more",
            ));
        }
        Ok(Json::Timestamp(micros(seconds, nanos)?))
    }

    fn value(&mut self, depth: u32) -> Result<Json, Fault> {
        self.input.count_value()?;
        let marker = self.input.byte()?;
        Ok(match marker {
            0x00..=0x7f => Json::Int(i64::from(marker)),
            0xe0..=0xff => Json::Int(i64::from(marker as i8)),
            0x80..=0x8f | 0xde | 0xdf => {
                let count = self.length(marker, 0x80, 0xde)?;
                Json::Object(self.map(count, depth + 1)?)
            }
            0x90..=0x9f | 0xdc | 0xdd => {
                let count = self.length(marker, 0x90, 0xdc)?;
                self.array(count, depth + 1)?
            }
            0xa0..=0xbf => Json::Str(text(self.input.take(u64::from(marker & 0x1f))?)?),
            0xc0 => Json::Null,
            0xc2 => Json::Bool(false),
            0xc3 => Json::Bool(true),
            0xc4..=0xc6 => {
                let count = self.sized(1 << (marker - 0xc4))?;
                Json::Bytes(self.input.take(count)?)
            }
            0xc7..=0xc9 => {
                let count = self.sized(1 << (marker - 0xc7))?;
                self.extension(count)?
            }
            0xca => float(f64::from(f32::from_be_bytes(self.input.take_array()?)))?,
            0xcb => float(f64::from_be_bytes(self.input.take_array()?))?,
            0xcc => unsigned(u64::from(self.input.byte()?)),
            0xcd => unsigned(u64::from(u16::from_be_bytes(self.input.take_array()?))),
            0xce => unsigned(u64::from(u32::from_be_bytes(self.input.take_array()?))),
            0xcf => unsigned(u64::from_be_bytes(self.input.take_array()?)),
            0xd0 => Json::Int(i64::from(self.input.byte()? as i8)),
            0xd1 => Json::Int(i64::from(i16::from_be_bytes(self.input.take_array()?))),
            0xd2 => Json::Int(i64::from(i32::from_be_bytes(self.input.take_array()?))),
            0xd3 => Json::Int(i64::from_be_bytes(self.input.take_array()?)),
            0xd4..=0xd8 => self.extension(1 << (marker - 0xd4))?,
            0xd9..=0xdb => {
                let count = self.sized(1 << (marker - 0xd9));
                Json::Str(text(self.input.take(count?)?)?)
            }
            _ => {
                return Err(Fault::bad(
                    "a byte that MessagePack never uses starts a value",
                ))
            }
        })
    }
}

impl<R: Read + Send> Records for MessagePack<R> {
    fn offset(&self) -> u64 {
        self.input.offset()
    }

    fn next(&mut self) -> Result<Option<Record>, Fault> {
        if matches!(self.mode, Mode::Start) {
            self.start()?;
        }
        match self.mode {
            Mode::Done => Ok(None),
            Mode::Stream => {
                if self.input.peek()?.is_none() {
                    self.mode = Mode::Done;
                    return Ok(None);
                }
                self.record().map(Some)
            }
            Mode::Array(0) => {
                self.mode = Mode::Done;
                if self.input.peek()?.is_some() {
                    return Err(Fault::bad("data follows the end of the array"));
                }
                Ok(None)
            }
            Mode::Array(left) => {
                self.mode = Mode::Array(left - 1);
                self.record().map(Some)
            }
            Mode::Start => unreachable!("start() leaves the start mode"),
        }
    }
}
