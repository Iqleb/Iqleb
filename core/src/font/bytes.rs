use super::error::FontError;

pub(super) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub(super) fn slice(&self, start: usize, end: usize) -> &'a [u8] {
        &self.data[start..end]
    }

    pub(super) fn position(&self) -> usize {
        self.pos
    }

    pub(super) fn take(&mut self, count: usize) -> Result<&'a [u8], FontError> {
        let end = self
            .pos
            .checked_add(count)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| FontError::damaged("it ends in the middle of a structure"))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub(super) fn u8(&mut self) -> Result<u8, FontError> {
        Ok(self.take(1)?[0])
    }

    pub(super) fn u16(&mut self) -> Result<u16, FontError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub(super) fn u16_le(&mut self) -> Result<u16, FontError> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub(super) fn u32_le(&mut self) -> Result<u32, FontError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub(super) fn i16(&mut self) -> Result<i16, FontError> {
        Ok(self.u16()? as i16)
    }

    pub(super) fn u32(&mut self) -> Result<u32, FontError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub(super) fn tag(&mut self) -> Result<[u8; 4], FontError> {
        let bytes = self.take(4)?;
        Ok([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    pub(super) fn base128(&mut self) -> Result<u32, FontError> {
        let mut value: u32 = 0;
        for index in 0..5 {
            let byte = self.u8()?;
            if index == 0 && byte == 0x80 {
                return Err(FontError::damaged("a table size has a leading zero byte"));
            }
            if value & 0xFE00_0000 != 0 {
                return Err(FontError::damaged("a table size does not fit 32 bits"));
            }
            value = (value << 7) | u32::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(FontError::damaged("a table size is longer than five bytes"))
    }

    pub(super) fn u255_16(&mut self) -> Result<u16, FontError> {
        match self.u8()? {
            253 => self.u16(),
            254 => Ok(506 + u16::from(self.u8()?)),
            255 => Ok(253 + u16::from(self.u8()?)),
            code => Ok(u16::from(code)),
        }
    }
}

pub(super) fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

pub(super) fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

pub(super) fn put_base128(out: &mut Vec<u8>, value: u32) {
    let mut groups = 1;
    while groups < 5 && value >> (7 * groups) != 0 {
        groups += 1;
    }
    for index in (0..groups).rev() {
        let mut byte = ((value >> (7 * index)) & 0x7F) as u8;
        if index != 0 {
            byte |= 0x80;
        }
        out.push(byte);
    }
}

pub(super) fn put_u255_16(out: &mut Vec<u8>, value: u16) {
    if value < 253 {
        out.push(value as u8);
    } else if value < 506 {
        out.push(255);
        out.push((value - 253) as u8);
    } else if value < 762 {
        out.push(254);
        out.push((value - 506) as u8);
    } else {
        out.push(253);
        put_u16(out, value);
    }
}

pub(super) fn pad4(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

pub(super) fn checksum(data: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    for chunk in data.chunks(4) {
        let mut word = [0_u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    sum
}
