use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek};
use std::path::Path;

use flate2::bufread::GzDecoder;
use flate2::Crc;

use crate::archive::error::ReadError;

pub(super) const BUFFER_BYTES: usize = 64 * 1024;
const MAGIC: [u8; 2] = [0x1f, 0x8b];
const TRAILER_BYTES: i64 = 8;
const CHECKSUM_FAULT: &str = "matching checksum";

#[derive(Debug, Clone, Default)]
pub(super) struct Header {
    pub(super) name: Option<Vec<u8>>,
    pub(super) mtime: u32,
}

#[derive(Debug)]
enum Fault {
    NotGzip,
    Trailing { offset: u64 },
    Checksum,
    Length { stored: u32, actual: u32 },
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotGzip => f.write_str("it does not start with the gzip signature"),
            Self::Trailing { offset } => write!(
                f,
                "bytes follow the end of the gzip data, starting at byte {offset}"
            ),
            Self::Checksum => f.write_str("its CRC32 check fails, so the data is damaged"),
            Self::Length { stored, actual } => write!(
                f,
                "its stored length (ISIZE) is {stored} but the data is {actual} bytes modulo 2^32"
            ),
        }
    }
}

impl std::error::Error for Fault {}

fn fault(fault: Fault) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, fault)
}

pub(super) fn failure(error: io::Error) -> ReadError {
    let reason = match error.kind() {
        ErrorKind::UnexpectedEof => "the data ends early, so the file is cut short".to_string(),
        ErrorKind::InvalidInput | ErrorKind::InvalidData => error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Fault>())
            .map_or_else(
                || format!("its data is damaged ({error})"),
                Fault::to_string,
            ),
        _ => return ReadError::Io(error),
    };
    ReadError::Damaged(format!("it is not a valid GZIP file: {reason}"))
}

enum Stage {
    Reading(Box<GzDecoder<BufReader<File>>>),
    Between(BufReader<File>),
    Done,
}

pub(super) struct Members {
    stage: Stage,
    crc: Crc,
    pub(super) count: u64,
    pub(super) header: Option<Header>,
}

impl Members {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            stage: Stage::Between(BufReader::with_capacity(BUFFER_BYTES, File::open(path)?)),
            crc: Crc::new(),
            count: 0,
            header: None,
        })
    }

    fn explain(&mut self, decoder: GzDecoder<BufReader<File>>, error: io::Error) -> io::Error {
        if error.kind() != ErrorKind::InvalidInput || !error.to_string().contains(CHECKSUM_FAULT) {
            return error;
        }
        let mut reader = decoder.into_inner();
        let mut trailer = [0_u8; TRAILER_BYTES as usize];
        if reader.seek_relative(-TRAILER_BYTES).is_err() || reader.read_exact(&mut trailer).is_err()
        {
            return error;
        }
        let stored = u32::from_le_bytes([trailer[4], trailer[5], trailer[6], trailer[7]]);
        let stored_crc = u32::from_le_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
        fault(if stored_crc != self.crc.sum() {
            Fault::Checksum
        } else {
            Fault::Length {
                stored,
                actual: self.crc.amount(),
            }
        })
    }
}

impl Read for Members {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match std::mem::replace(&mut self.stage, Stage::Done) {
                Stage::Reading(mut decoder) => match decoder.read(buf) {
                    Ok(read) if read > 0 || buf.is_empty() => {
                        self.crc.update(&buf[..read]);
                        self.stage = Stage::Reading(decoder);
                        return Ok(read);
                    }
                    Ok(_) => self.stage = Stage::Between(decoder.into_inner()),
                    Err(error) => return Err(self.explain(*decoder, error)),
                },
                Stage::Between(mut reader) => {
                    let offset = reader.stream_position()?;
                    let head = reader.fill_buf()?;
                    if head.is_empty() {
                        return Ok(0);
                    }
                    if !head.starts_with(&MAGIC) {
                        return Err(fault(if self.count == 0 {
                            Fault::NotGzip
                        } else {
                            Fault::Trailing { offset }
                        }));
                    }
                    let decoder = GzDecoder::new(reader);
                    if self.count == 0 {
                        self.header = decoder.header().map(|header| Header {
                            name: header.filename().map(<[u8]>::to_vec),
                            mtime: header.mtime(),
                        });
                    }
                    self.count += 1;
                    self.crc = Crc::new();
                    self.stage = Stage::Reading(Box::new(decoder));
                }
                Stage::Done => return Ok(0),
            }
        }
    }
}
