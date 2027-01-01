use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Take};

use bzip2::read::BzDecoder;
use flate2::read::DeflateDecoder;
use liblzma::read::XzDecoder;
use liblzma::stream::{Filters, Stream};

use super::header::Folder;
use crate::archive::error::ReadError;

pub(super) const BUFFER_BYTES: usize = 64 * 1024;
const LZMA_BASE_BYTES: u64 = 64 * 1024;
const BZIP2_BYTES: u64 = 4 << 20;
const DEFLATE_BYTES: u64 = 256 * 1024;
const MIN_DICTIONARY: u64 = 4096;
const STORED_CHUNK_BYTES: usize = 1 << 16;

const AES: u64 = 0x06f1_0701;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    Copy,
    Lzma,
    Lzma2,
    Bzip2,
    Deflate,
}

impl Method {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Lzma => "lzma",
            Self::Lzma2 => "lzma2",
            Self::Bzip2 => "bzip2",
            Self::Deflate => "deflate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    Delta,
    X86,
    PowerPc,
    Ia64,
    Arm,
    ArmThumb,
    Sparc,
    Arm64,
    RiscV,
}

#[derive(Debug, Clone)]
pub(super) struct Plan {
    pub method: Method,
    props: Vec<u8>,
    size: u64,
    filters: Vec<(Filter, Vec<u8>)>,
}

pub(super) enum Planned {
    Encrypted,
    Ready(Plan),
}

fn method_of(id: u64) -> Option<Method> {
    Some(match id {
        0x00 => Method::Copy,
        0x03_01_01 => Method::Lzma,
        0x21 => Method::Lzma2,
        0x04_02_02 => Method::Bzip2,
        0x04_01_08 => Method::Deflate,
        _ => return None,
    })
}

fn filter_of(id: u64) -> Option<Filter> {
    Some(match id {
        0x03 => Filter::Delta,
        0x04 | 0x03_03_01_03 => Filter::X86,
        0x05 | 0x03_03_02_05 => Filter::PowerPc,
        0x06 | 0x03_03_04_01 => Filter::Ia64,
        0x07 | 0x03_03_05_01 => Filter::Arm,
        0x08 | 0x03_03_07_01 => Filter::ArmThumb,
        0x09 | 0x03_03_08_05 => Filter::Sparc,
        0x0a => Filter::Arm64,
        0x0b => Filter::RiscV,
        _ => return None,
    })
}

fn coder_name(id: u64) -> String {
    match id {
        0x03_03_01_1b => "BCJ2".to_string(),
        0x03_04_01 => "PPMd".to_string(),
        0x04_01_09 => "Deflate64".to_string(),
        _ => format!("coder 0x{id:x}"),
    }
}

fn unsupported(id: u64) -> ReadError {
    ReadError::Unsupported(format!(
        "it uses {}, which Iqleb does not read; repack it with LZMA, LZMA2, BZip2, Deflate or Copy",
        coder_name(id)
    ))
}

pub(super) fn plan(folder: &Folder) -> Result<Planned, ReadError> {
    if folder.coders.iter().any(|coder| coder.id == AES) {
        return Ok(Planned::Encrypted);
    }
    if let Some(coder) = folder.coders.iter().find(|coder| !coder.simple) {
        return Err(unsupported(coder.id));
    }
    let [start] = folder.packed[..] else {
        return Err(unsupported(folder.coders[0].id));
    };
    let broken =
        || ReadError::Damaged("its header is damaged (a folder's coders do not chain)".into());
    if folder.bind_pairs.len() + 1 != folder.coders.len() {
        return Err(broken());
    }
    let mut order = vec![usize::try_from(start).map_err(|_| broken())?];
    while let Some((bound, _)) = folder
        .bind_pairs
        .iter()
        .find(|(_, out)| *out == *order.last().unwrap_or(&0) as u64)
    {
        let next = usize::try_from(*bound).map_err(|_| broken())?;
        if order.len() >= folder.coders.len() || order.contains(&next) {
            return Err(broken());
        }
        order.push(next);
    }
    if order.len() != folder.coders.len() || order.iter().any(|i| *i >= folder.coders.len()) {
        return Err(broken());
    }
    let first = &folder.coders[order[0]];
    let method = method_of(first.id).ok_or_else(|| unsupported(first.id))?;
    let filters = order[1..]
        .iter()
        .map(|index| {
            let coder = &folder.coders[*index];
            filter_of(coder.id)
                .map(|filter| (filter, coder.props.clone()))
                .ok_or_else(|| unsupported(coder.id))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let plan = Plan {
        method,
        props: first.props.clone(),
        size: folder.unpack_sizes[order[0]],
        filters,
    };
    plan.validate()?;
    Ok(Planned::Ready(plan))
}

impl Plan {
    fn validate(&self) -> Result<(), ReadError> {
        match self.method {
            Method::Lzma if self.props.len() != 5 || self.props[0] >= 9 * 5 * 5 => Err(
                ReadError::Damaged("its header is damaged (LZMA properties)".into()),
            ),
            Method::Lzma2 if self.props.len() != 1 || self.props[0] > 40 => Err(
                ReadError::Damaged("its header is damaged (LZMA2 properties)".into()),
            ),
            _ => Ok(()),
        }
    }

    pub(super) fn dictionary(&self) -> u64 {
        match self.method {
            Method::Lzma => u64::from(u32::from_le_bytes([
                self.props[1],
                self.props[2],
                self.props[3],
                self.props[4],
            ]))
            .max(MIN_DICTIONARY),
            Method::Lzma2 if self.props[0] == 40 => u64::from(u32::MAX),
            Method::Lzma2 => {
                let shift = u32::from(self.props[0] / 2) + 11;
                ((2 | u64::from(self.props[0] & 1)) << shift).max(MIN_DICTIONARY)
            }
            _ => 0,
        }
    }

    pub(super) fn memory(&self) -> u64 {
        let overhead = BUFFER_BYTES as u64;
        overhead
            + match self.method {
                Method::Copy => 0,
                Method::Deflate => DEFLATE_BYTES,
                Method::Bzip2 => BZIP2_BYTES,
                Method::Lzma => {
                    let packed = u64::from(self.props[0]);
                    let literal_bits = packed % 9 + (packed / 9) % 5;
                    self.dictionary() + LZMA_BASE_BYTES + ((2 * 0x300_u64) << literal_bits)
                }
                Method::Lzma2 => self.dictionary() + LZMA_BASE_BYTES + ((2 * 0x300_u64) << 4),
            }
    }

    pub(super) fn open(&self, input: Take<BufReader<File>>) -> Result<Box<dyn Read>, ReadError> {
        if self.filters.is_empty() {
            return self.base(input);
        }
        let mut chain = Filters::new();
        for (filter, props) in self.filters.iter().rev() {
            add_filter(&mut chain, *filter, props)?;
        }
        let source: Box<dyn Read> = if self.method == Method::Lzma2 {
            chain.lzma2_properties(&self.props).map_err(options_error)?;
            Box::new(input)
        } else {
            chain.lzma2_properties(&[0]).map_err(options_error)?;
            Box::new(StoredChunks::new(self.base(input)?))
        };
        let stream = Stream::new_raw_decoder(&chain).map_err(options_error)?;
        Ok(Box::new(XzDecoder::new_stream(source, stream)))
    }

    fn base(&self, input: Take<BufReader<File>>) -> Result<Box<dyn Read>, ReadError> {
        Ok(match self.method {
            Method::Copy => Box::new(input),
            Method::Deflate => Box::new(DeflateDecoder::new(input)),
            Method::Bzip2 => Box::new(BzDecoder::new(input)),
            Method::Lzma => {
                let mut header = self.props.clone();
                header.extend_from_slice(&self.size.to_le_bytes());
                let stream = Stream::new_lzma_decoder(u64::MAX).map_err(options_error)?;
                Box::new(XzDecoder::new_stream(
                    Cursor::new(header).chain(input),
                    stream,
                ))
            }
            Method::Lzma2 => {
                let mut chain = Filters::new();
                chain.lzma2_properties(&self.props).map_err(options_error)?;
                let stream = Stream::new_raw_decoder(&chain).map_err(options_error)?;
                Box::new(XzDecoder::new_stream(input, stream))
            }
        })
    }
}

struct StoredChunks<R> {
    inner: R,
    chunk: Vec<u8>,
    at: usize,
    first: bool,
    done: bool,
}

impl<R: Read> StoredChunks<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            chunk: Vec::new(),
            at: 0,
            first: true,
            done: false,
        }
    }

    fn refill(&mut self) -> io::Result<()> {
        self.chunk.clear();
        self.chunk.resize(3 + STORED_CHUNK_BYTES, 0);
        let mut filled = 0;
        while filled < STORED_CHUNK_BYTES {
            let read = self.inner.read(&mut self.chunk[3 + filled..])?;
            if read == 0 {
                break;
            }
            filled += read;
        }
        self.at = 0;
        if filled == 0 {
            self.chunk.clear();
            self.chunk.push(0);
            self.done = true;
            return Ok(());
        }
        self.chunk.truncate(3 + filled);
        self.chunk[0] = if self.first { 1 } else { 2 };
        self.chunk[1] = ((filled - 1) >> 8) as u8;
        self.chunk[2] = (filled - 1) as u8;
        self.first = false;
        Ok(())
    }
}

impl<R: Read> Read for StoredChunks<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at == self.chunk.len() {
            if self.done {
                return Ok(0);
            }
            self.refill()?;
        }
        let count = buf.len().min(self.chunk.len() - self.at);
        buf[..count].copy_from_slice(&self.chunk[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

fn options_error(error: liblzma::stream::Error) -> ReadError {
    ReadError::Damaged(format!("its header is damaged (coder properties: {error})"))
}

fn add_filter(chain: &mut Filters, filter: Filter, props: &[u8]) -> Result<(), ReadError> {
    match filter {
        Filter::Delta => chain.delta_properties(props),
        Filter::X86 => chain.x86_properties(props),
        Filter::PowerPc => chain.powerpc_properties(props),
        Filter::Ia64 => chain.ia64_properties(props),
        Filter::Arm => chain.arm_properties(props),
        Filter::ArmThumb => chain.arm_thumb_properties(props),
        Filter::Sparc => chain.sparc_properties(props),
        Filter::Arm64 => chain.arm64_properties(props),
        Filter::RiscV => chain.riscv_properties(props),
    }
    .map(|_| ())
    .map_err(options_error)
}
