use std::io::{BufRead, Seek};

use super::super::bytes::damaged;
use super::super::error::CodecError;

const fn crc8_table() -> [u8; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = index as u8;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

const fn crc16_table() -> [u16; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = (index as u16) << 8;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

static CRC8: [u8; 256] = crc8_table();
static CRC16: [u16; 256] = crc16_table();

pub(super) fn crc8(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0, |crc, byte| CRC8[usize::from(crc ^ byte)])
}

pub(super) fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, byte| {
        (crc << 8) ^ CRC16[usize::from((crc >> 8) as u8 ^ byte)]
    })
}

pub(super) struct BitReader<R> {
    inner: R,
    acc: u64,
    bits: u32,
    crc8: u8,
    crc16: u16,
}

impl<R: BufRead> BitReader<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            acc: 0,
            bits: 0,
            crc8: 0,
            crc16: 0,
        }
    }

    pub fn start_frame(&mut self) {
        self.crc8 = 0;
        self.crc16 = 0;
    }

    pub fn crc8(&self) -> u8 {
        self.crc8
    }

    pub fn crc16(&self) -> u16 {
        self.crc16
    }

    pub fn at_end(&mut self, end: Option<u64>) -> Result<bool, CodecError>
    where
        R: Seek,
    {
        if let Some(end) = end {
            let at = self.inner.stream_position()?;
            if at > end {
                return Err(damaged("a frame runs past the end of the audio data"));
            }
            if at == end {
                return Ok(true);
            }
        }
        Ok(self.inner.fill_buf()?.is_empty())
    }

    fn fetch(&mut self) -> Result<(), CodecError> {
        let byte = *self
            .inner
            .fill_buf()?
            .first()
            .ok_or_else(|| damaged("the file ends inside a frame"))?;
        self.inner.consume(1);
        self.crc8 = CRC8[usize::from(self.crc8 ^ byte)];
        self.crc16 = (self.crc16 << 8) ^ CRC16[usize::from((self.crc16 >> 8) as u8 ^ byte)];
        self.acc = (self.acc << 8) | u64::from(byte);
        self.bits += 8;
        Ok(())
    }

    pub fn read(&mut self, count: u32) -> Result<u64, CodecError> {
        if count == 0 {
            return Ok(0);
        }
        while self.bits < count {
            self.fetch()?;
        }
        self.bits -= count;
        Ok((self.acc >> self.bits) & ((1_u64 << count) - 1))
    }

    pub fn signed(&mut self, count: u32) -> Result<i64, CodecError> {
        let value = self.read(count)?;
        let shift = 64 - count;
        Ok(((value << shift) as i64) >> shift)
    }

    pub fn unary(&mut self) -> Result<u64, CodecError> {
        let mut zeros = 0_u64;
        loop {
            if self.bits == 0 {
                self.fetch()?;
            }
            let window = self.acc << (64 - self.bits);
            let run = window.leading_zeros().min(self.bits);
            zeros += u64::from(run);
            if run < self.bits {
                self.bits -= run + 1;
                return Ok(zeros);
            }
            self.bits = 0;
        }
    }

    pub fn align(&mut self) -> Result<(), CodecError> {
        if self.read(self.bits)? != 0 {
            return Err(damaged("a frame has non-zero padding bits"));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct BitWriter {
    bytes: Vec<u8>,
    acc: u64,
    bits: u32,
}

impl BitWriter {
    pub fn write(&mut self, value: u64, count: u32) {
        if count == 0 {
            return;
        }
        self.acc = (self.acc << count) | (value & ((1_u64 << count) - 1));
        self.bits += count;
        while self.bits >= 8 {
            self.bits -= 8;
            self.bytes.push((self.acc >> self.bits) as u8);
        }
    }

    pub fn write_signed(&mut self, value: i64, count: u32) {
        self.write(value as u64, count);
    }

    pub fn unary(&mut self, mut zeros: u64) {
        while zeros >= 32 {
            self.write(0, 32);
            zeros -= 32;
        }
        self.write(1, zeros as u32 + 1);
    }

    pub fn align(&mut self) {
        if self.bits > 0 {
            self.write(0, 8 - self.bits);
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}
