use std::io::{self, Cursor, ErrorKind, Read};

use super::{SafetyCode, SafetyError};

const CHUNK_BYTES: usize = 16 * 1024;
const MAX_PREALLOCATED_BYTES: usize = 1 << 20;
const MAX_DECODED_BYTES: u64 = super::GIB;

#[derive(Clone, Copy)]
enum Encoding {
    Unsniffed,
    Utf8,
    Utf16 { big_endian: bool },
}

pub(crate) struct XmlDecoder<R> {
    inner: R,
    part: String,
    encoding: Encoding,
    head: [u8; 2],
    head_len: usize,
    head_pos: usize,
    decoded: Vec<u8>,
    decoded_pos: usize,
    spare: Option<u8>,
    high: Option<u16>,
    finished: bool,
    declaration_done: bool,
}

impl<R: Read> XmlDecoder<R> {
    pub(crate) fn new(inner: R, part: &str) -> Self {
        Self {
            inner,
            part: part.to_owned(),
            encoding: Encoding::Unsniffed,
            head: [0; 2],
            head_len: 0,
            head_pos: 0,
            decoded: Vec::new(),
            decoded_pos: 0,
            spare: None,
            high: None,
            finished: false,
            declaration_done: false,
        }
    }

    fn invalid(&self, detail: &str) -> io::Error {
        io::Error::new(
            ErrorKind::InvalidData,
            SafetyError::new(
                SafetyCode::Malformed,
                "xml",
                format!("{}: {detail}", self.part),
            ),
        )
    }

    fn sniff(&mut self) -> io::Result<()> {
        while self.head_len < self.head.len() {
            let read = self.inner.read(&mut self.head[self.head_len..])?;
            if read == 0 {
                break;
            }
            self.head_len += read;
        }
        self.encoding = match self.head[..self.head_len] {
            [0xFF, 0xFE] => Encoding::Utf16 { big_endian: false },
            [0xFE, 0xFF] => Encoding::Utf16 { big_endian: true },
            [0x3C, 0x00] | [0x00, 0x3C] => {
                self.encoding = Encoding::Utf8;
                return Err(self.invalid("UTF-16 XML without a byte-order mark is not supported"));
            }
            _ => Encoding::Utf8,
        };
        if matches!(self.encoding, Encoding::Utf16 { .. }) {
            self.head_len = 0;
        }
        Ok(())
    }

    fn refill(&mut self, big_endian: bool) -> io::Result<()> {
        self.decoded.clear();
        self.decoded_pos = 0;
        let mut chunk = [0u8; CHUNK_BYTES];
        let mut filled = usize::from(self.spare.is_some());
        if let Some(byte) = self.spare.take() {
            chunk[0] = byte;
        }
        let read = self.inner.read(&mut chunk[filled..])?;
        if read == 0 {
            self.finished = true;
            return match (filled, self.high) {
                (0, None) => Ok(()),
                (0, Some(_)) => Err(self.invalid("UTF-16 part ends inside a surrogate pair")),
                _ => Err(self.invalid("UTF-16 part has an odd number of bytes")),
            };
        }
        filled += read;
        if filled % 2 == 1 {
            self.spare = Some(chunk[filled - 1]);
            filled -= 1;
        }
        for pair in chunk[..filled].as_chunks::<2>().0 {
            let unit = if big_endian {
                u16::from_be_bytes([pair[0], pair[1]])
            } else {
                u16::from_le_bytes([pair[0], pair[1]])
            };
            let scalar = match (self.high.take(), unit) {
                (None, 0xD800..=0xDBFF) => {
                    self.high = Some(unit);
                    continue;
                }
                (Some(high), 0xDC00..=0xDFFF) => {
                    0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(unit) - 0xDC00)
                }
                (None, 0xDC00..=0xDFFF) | (Some(_), _) => {
                    return Err(self.invalid("UTF-16 part has an unpaired surrogate"));
                }
                (None, unit) => u32::from(unit),
            };
            let character = char::from_u32(scalar)
                .ok_or_else(|| self.invalid("UTF-16 part has an invalid scalar value"))?;
            let mut encoded = [0u8; 4];
            self.decoded
                .extend_from_slice(character.encode_utf8(&mut encoded).as_bytes());
        }
        if !self.declaration_done {
            self.declaration_done = true;
            declare_utf8(&mut self.decoded);
        }
        Ok(())
    }
}

impl<R: Read> Read for XmlDecoder<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if matches!(self.encoding, Encoding::Unsniffed) {
            self.sniff()?;
        }
        match self.encoding {
            Encoding::Utf16 { big_endian } => {
                while self.decoded_pos == self.decoded.len() {
                    if self.finished {
                        return Ok(0);
                    }
                    self.refill(big_endian)?;
                }
                let count = buffer.len().min(self.decoded.len() - self.decoded_pos);
                buffer[..count]
                    .copy_from_slice(&self.decoded[self.decoded_pos..self.decoded_pos + count]);
                self.decoded_pos += count;
                Ok(count)
            }
            _ if self.head_pos < self.head_len => {
                let count = buffer.len().min(self.head_len - self.head_pos);
                buffer[..count].copy_from_slice(&self.head[self.head_pos..self.head_pos + count]);
                self.head_pos += count;
                Ok(count)
            }
            _ => self.inner.read(buffer),
        }
    }
}

fn declare_utf8(decoded: &mut Vec<u8>) {
    let Ok(text) = std::str::from_utf8(decoded) else {
        return;
    };
    let Some(end) = text
        .strip_prefix("<?xml")
        .and_then(|rest| rest.find("?>"))
        .map(|offset| offset + "<?xml".len())
    else {
        return;
    };
    let declaration = &text[..end];
    let Some(value_start) = declaration.find("encoding").and_then(|at| {
        declaration[at..]
            .find(['"', '\''])
            .map(|quote| at + quote + 1)
    }) else {
        return;
    };
    let quote = declaration.as_bytes()[value_start - 1] as char;
    let Some(value_len) = declaration[value_start..].find(quote) else {
        return;
    };
    decoded.splice(value_start..value_start + value_len, *b"UTF-8");
}

pub(crate) fn decode_xml_part(part: &str, bytes: Vec<u8>) -> Result<Vec<u8>, SafetyError> {
    let is_xml = part.ends_with(".xml") || part.ends_with(".rels");
    if !is_xml || !matches!(bytes.get(..2), Some([0xFF, 0xFE] | [0xFE, 0xFF])) {
        return Ok(bytes);
    }
    let mut decoded = Vec::with_capacity(bytes.len().min(MAX_PREALLOCATED_BYTES));
    XmlDecoder::new(Cursor::new(bytes), part)
        .take(MAX_DECODED_BYTES + 1)
        .read_to_end(&mut decoded)
        .map_err(|error| {
            error
                .get_ref()
                .and_then(|source| source.downcast_ref::<SafetyError>())
                .cloned()
                .unwrap_or_else(|| {
                    SafetyError::new(SafetyCode::Malformed, "xml", format!("{part}: {error}"))
                })
        })?;
    if decoded.len() as u64 > MAX_DECODED_BYTES {
        return Err(SafetyError::limit(
            "xml",
            "decoded XML bytes",
            decoded.len() as u64,
            MAX_DECODED_BYTES,
        ));
    }
    Ok(decoded)
}
