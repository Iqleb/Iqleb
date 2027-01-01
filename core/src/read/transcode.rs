use std::io::{self, Read};

use super::guard::ExpansionTrip;
use crate::{Detail, InputEncoding, IqlebError, Ours};

const CHUNK: usize = 16 * 1024;
const MULTI_BYTE_OUTPUT: usize = 64 * 1024;

pub(super) const WINDOWS_1252_C1: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
    0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

pub(crate) fn windows_1252(byte: u8) -> Option<char> {
    match byte {
        0x80..=0x9F => match WINDOWS_1252_C1[usize::from(byte - 0x80)] {
            0 => None,
            code => char::from_u32(u32::from(code)),
        },
        _ => Some(char::from(byte)),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Fault {
    path: String,
    encoding: InputEncoding,
    line: usize,
    offset: u64,
    byte: Option<u8>,
}

impl Fault {
    pub(crate) fn to_error(&self) -> IqlebError {
        IqlebError::InvalidData {
            path: self.path.clone(),
            expected: Detail::name(format!("{} text", self.encoding)),
            detail: Detail::ours(Ours::InvalidEncodedText {
                encoding: self.encoding,
                line: self.line,
                offset: self.offset,
                byte: self.byte,
            }),
        }
    }
}

pub(super) struct Transcoder<R> {
    inner: R,
    encoding: InputEncoding,
    path: String,
    trip: ExpansionTrip,
    chunk: usize,
    raw: Vec<u8>,
    out: Vec<u8>,
    out_pos: usize,
    consumed: u64,
    lines: usize,
    ended: bool,
    fault: Option<Fault>,
    multi_byte: Option<encoding_rs::Decoder>,
}

impl<R: Read> Transcoder<R> {
    pub(super) fn new(
        inner: R,
        encoding: InputEncoding,
        path: &std::path::Path,
        trip: ExpansionTrip,
        start_offset: u64,
    ) -> Self {
        let mut transcoder = Self::with_chunk(inner, encoding, path, trip, CHUNK);
        transcoder.consumed = start_offset;
        transcoder
    }

    fn with_chunk(
        inner: R,
        encoding: InputEncoding,
        path: &std::path::Path,
        trip: ExpansionTrip,
        chunk: usize,
    ) -> Self {
        Self {
            inner,
            encoding,
            path: path.display().to_string(),
            trip,
            chunk,
            raw: Vec::new(),
            out: Vec::new(),
            out_pos: 0,
            consumed: 0,
            lines: 0,
            ended: false,
            fault: None,
            multi_byte: match encoding {
                InputEncoding::Gbk => Some(encoding_rs::GBK.new_decoder_without_bom_handling()),
                InputEncoding::Big5 => Some(encoding_rs::BIG5.new_decoder_without_bom_handling()),
                _ => None,
            },
        }
    }

    fn fail(&mut self, at: usize, byte: Option<u8>) {
        self.fault = Some(Fault {
            path: self.path.clone(),
            encoding: self.encoding,
            line: self.lines + 1,
            offset: self.consumed + at as u64,
            byte,
        });
    }

    fn push(&mut self, c: char) {
        self.lines += usize::from(c == '\n');
        let mut utf8 = [0u8; 4];
        self.out
            .extend_from_slice(c.encode_utf8(&mut utf8).as_bytes());
    }

    fn decode(&mut self) {
        let end = match self.encoding {
            InputEncoding::Windows1252 => self.decode_single_byte(windows_1252),
            InputEncoding::CodePage(page) => {
                self.decode_single_byte(|byte| super::code_page::decode_byte(page, byte))
            }
            InputEncoding::Utf16Le => self.decode_utf16(u16::from_le_bytes),
            InputEncoding::Utf16Be => self.decode_utf16(u16::from_be_bytes),
            InputEncoding::Gbk | InputEncoding::Big5 => self.decode_multi_byte(),
            InputEncoding::Utf8 => unreachable!("UTF-8 input is never transcoded"),
        };
        if self.fault.is_none() && self.ended && end < self.raw.len() {
            let at = end;
            self.fail(at, Some(self.raw[at]));
        }
        self.consumed += end as u64;
        self.raw.drain(..end);
    }

    fn decode_single_byte(&mut self, map: impl Fn(u8) -> Option<char>) -> usize {
        for at in 0..self.raw.len() {
            let byte = self.raw[at];
            match map(byte) {
                Some(c) => self.push(c),
                None => {
                    self.fail(at, Some(byte));
                    return at;
                }
            }
        }
        self.raw.len()
    }

    fn decode_multi_byte(&mut self) -> usize {
        let mut decoder = self
            .multi_byte
            .take()
            .expect("a multi-byte encoding has a decoder");
        let mut decoded = vec![0u8; MULTI_BYTE_OUTPUT];
        let mut offset = 0;
        let end = loop {
            let (result, read, written) = decoder.decode_to_utf8_without_replacement(
                &self.raw[offset..],
                &mut decoded,
                self.ended,
            );
            self.lines += decoded[..written].iter().filter(|b| **b == b'\n').count();
            self.out.extend_from_slice(&decoded[..written]);
            offset += read;
            match result {
                encoding_rs::DecoderResult::InputEmpty => break self.raw.len(),
                encoding_rs::DecoderResult::OutputFull => {}
                encoding_rs::DecoderResult::Malformed(length, after) => {
                    let at = offset.saturating_sub(usize::from(length) + usize::from(after));
                    self.fail(at, self.raw.get(at).copied());
                    break at;
                }
            }
        };
        self.multi_byte = Some(decoder);
        end
    }

    fn decode_utf16(&mut self, unit: fn([u8; 2]) -> u16) -> usize {
        let mut at = 0;
        while at + 2 <= self.raw.len() {
            let first = unit([self.raw[at], self.raw[at + 1]]);
            let (code, width) = match first {
                0xD800..=0xDBFF => {
                    if at + 4 > self.raw.len() {
                        if self.ended {
                            self.fail(at, None);
                            return at;
                        }
                        break;
                    }
                    let second = unit([self.raw[at + 2], self.raw[at + 3]]);
                    if !(0xDC00..=0xDFFF).contains(&second) {
                        self.fail(at, None);
                        return at;
                    }
                    (
                        0x10000
                            + ((u32::from(first) - 0xD800) << 10)
                            + (u32::from(second) - 0xDC00),
                        4,
                    )
                }
                0xDC00..=0xDFFF => {
                    self.fail(at, None);
                    return at;
                }
                _ => (u32::from(first), 2),
            };
            self.push(char::from_u32(code).expect("surrogates are paired and validated"));
            at += width;
        }
        at
    }

    fn refill(&mut self) -> io::Result<()> {
        self.out.clear();
        self.out_pos = 0;
        while self.out.is_empty() && self.fault.is_none() && !self.ended {
            let filled = self.raw.len();
            self.raw.resize(filled + self.chunk, 0);
            let read = self.inner.read(&mut self.raw[filled..]);
            let read = match read {
                Ok(read) => read,
                Err(e) => {
                    self.raw.truncate(filled);
                    return Err(e);
                }
            };
            self.raw.truncate(filled + read);
            self.ended = read == 0;
            self.decode();
        }
        Ok(())
    }

    fn fault_error(&self) -> Option<io::Error> {
        let fault = self.fault.as_ref()?;
        let error = fault.to_error();
        self.trip.record(fault.clone());
        Some(io::Error::new(io::ErrorKind::InvalidData, error))
    }
}

impl<R: Read> Read for Transcoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.out_pos == self.out.len() {
            self.refill()?;
        }
        if self.out_pos < self.out.len() {
            let n = buf.len().min(self.out.len() - self.out_pos);
            buf[..n].copy_from_slice(&self.out[self.out_pos..self.out_pos + n]);
            self.out_pos += n;
            return Ok(n);
        }
        match self.fault_error() {
            Some(error) => Err(error),
            None => Ok(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::path::Path;

    fn decode(
        bytes: &[u8],
        encoding: InputEncoding,
        chunk: usize,
    ) -> (String, Option<std::io::Error>, ExpansionTrip) {
        let trip = ExpansionTrip::default();
        let mut reader = Transcoder::with_chunk(
            Cursor::new(bytes.to_vec()),
            encoding,
            Path::new("fixture.csv"),
            trip.clone(),
            chunk,
        );
        let mut decoded = Vec::new();
        let error = reader.read_to_end(&mut decoded).err();
        (String::from_utf8(decoded).unwrap(), error, trip)
    }

    fn utf16(text: &str, unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
        text.encode_utf16().flat_map(unit).collect()
    }

    #[test]
    fn utf16_decodes_across_every_chunk_boundary() {
        let text = "id;name\n1;Zoë 😀 – “quoted”\n2;日本語\n";
        for (encoding, unit) in [
            (
                InputEncoding::Utf16Le,
                u16::to_le_bytes as fn(u16) -> [u8; 2],
            ),
            (
                InputEncoding::Utf16Be,
                u16::to_be_bytes as fn(u16) -> [u8; 2],
            ),
        ] {
            let bytes = utf16(text, unit);
            for chunk in 1..=9 {
                let (decoded, error, _) = decode(&bytes, encoding, chunk);
                assert!(error.is_none(), "{encoding} chunk {chunk}");
                assert_eq!(decoded, text, "{encoding} chunk {chunk}");
            }
        }
    }

    #[test]
    fn windows_1252_maps_the_c1_range_and_latin_1_range() {
        let (decoded, error, _) = decode(
            &[0x80, 0x93, b'a', 0x94, 0x96, 0x99, 0xE9, 0xFF, b'\n'],
            InputEncoding::Windows1252,
            3,
        );
        assert!(error.is_none());
        assert_eq!(decoded, "€“a”–™éÿ\n");
    }

    #[test]
    fn an_undefined_windows_1252_byte_is_refused_with_its_context() {
        let (decoded, error, trip) =
            decode(b"id,name\n1,Ana\n2,\x81x\n", InputEncoding::Windows1252, 4);
        assert_eq!(decoded, "id,name\n1,Ana\n2,");
        assert!(error.is_some());
        let refused = trip.promote(IqlebError::EmptyInput {
            path: "x".into(),
            detail: Detail::None,
        });
        let message = refused.to_string();
        assert!(message.contains("byte 0x81"), "{message}");
        assert!(message.contains("offset 16"), "{message}");
        assert!(message.contains("line 3"), "{message}");
    }

    #[test]
    fn an_unpaired_surrogate_and_a_dangling_byte_are_refused() {
        let lone_high = utf16("a\n\u{1F600}", u16::to_le_bytes)[..6].to_vec();
        let (decoded, error, _) = decode(&lone_high, InputEncoding::Utf16Le, 2);
        assert_eq!(decoded, "a\n");
        assert!(error.is_some());

        let (_, error, _) = decode(&[0x00, 0xDC, 0x41, 0x00], InputEncoding::Utf16Le, 8);
        assert!(error.is_some());

        let (decoded, error, trip) = decode(&[b'a', 0x00, b'b'], InputEncoding::Utf16Le, 8);
        assert_eq!(decoded, "a");
        assert!(error.is_some());
        assert!(trip
            .promote(IqlebError::EmptyInput {
                path: "x".into(),
                detail: Detail::None,
            })
            .to_string()
            .contains("byte offset 2"));
    }
}
