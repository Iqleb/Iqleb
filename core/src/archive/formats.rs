use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use super::cab::CabReader;
use super::codec::Codec;
use super::entry::{ContainerInfo, Entry};
use super::error::ReadError;
use super::gzip::{GzipReader, GzipWriter};
use super::iso::IsoReader;
use super::limits::ArchiveLimits;
use super::notes::ArchiveNote;
use super::pipeline::{EntryReader, EntryWriter, WriterCaps};
use super::sevenz::{SevenZReader, SevenZWriter, SIGNATURE as SEVEN_ZIP_SIGNATURE};
use super::single::{CodecReader, CodecWriter};
use super::tar::{looks_like_tar, TarReader, TarWriter};
use super::zip::{ZipReader, ZipWriter};
use super::OutputSink;
use crate::cancel::ConversionCancellation;

const SNIFF_BYTES: usize = 512;
const ISO_DESCRIPTOR_MARKER: u64 = 16 * 2048 + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    TarZst,
    TarXz,
    TarBz2,
    SevenZ,
    Gzip,
    Zstd,
    Xz,
    Bzip2,
    Lz4,
    Cab,
    Iso,
}

impl ArchiveFormat {
    pub fn is_single_file(self) -> bool {
        matches!(
            self,
            Self::Gzip | Self::Zstd | Self::Xz | Self::Bzip2 | Self::Lz4
        )
    }
}

pub enum AnyReader {
    Zip(Box<ZipReader>),
    Tar(Box<TarReader>),
    SevenZ(Box<SevenZReader>),
    Gzip(Box<GzipReader>),
    Single(Box<CodecReader>),
    Cab(Box<CabReader>),
    Iso(Box<IsoReader>),
}

pub enum AnyWriter {
    Zip(ZipWriter),
    Tar(TarWriter),
    SevenZ(Box<SevenZWriter>),
    Gzip(GzipWriter),
    Single(CodecWriter),
}

fn fill(reader: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

fn is_iso(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let mut marker = [0_u8; 5];
    file.seek(SeekFrom::Start(ISO_DESCRIPTOR_MARKER))?;
    Ok(fill(&mut file, &mut marker)? == marker.len()
        && (&marker == b"CD001" || &marker == b"BEA01"))
}

pub fn detect(path: &Path) -> io::Result<Option<ArchiveFormat>> {
    let mut head = [0_u8; SNIFF_BYTES];
    let len = fill(&mut File::open(path)?, &mut head)?;
    let head = &head[..len];
    let tar = head.iter().any(|byte| *byte != 0) && looks_like_tar(head);
    let written_checksum = tar
        && head[148..156]
            .iter()
            .find(|byte| **byte != b' ')
            .is_some_and(|byte| (b'0'..=b'7').contains(byte));
    if !written_checksum
        && [&b"PK\x03\x04"[..], b"PK\x05\x06", b"PK\x07\x08", b"PK00"]
            .iter()
            .any(|signature| head.starts_with(signature))
    {
        return Ok(Some(ArchiveFormat::Zip));
    }
    if !written_checksum && head.starts_with(&SEVEN_ZIP_SIGNATURE) {
        return Ok(Some(ArchiveFormat::SevenZ));
    }
    if !written_checksum && head.starts_with(b"MSCF") {
        return Ok(Some(ArchiveFormat::Cab));
    }
    for (codec, format) in [
        (Codec::Gzip, ArchiveFormat::TarGz),
        (Codec::Zstd, ArchiveFormat::TarZst),
        (Codec::Xz, ArchiveFormat::TarXz),
        (Codec::Bzip2, ArchiveFormat::TarBz2),
    ] {
        if codec.starts(head) {
            let mut inner = [0_u8; SNIFF_BYTES];
            let inner_len = codec
                .open(path, &ArchiveLimits::default(), 0, false)
                .map_or(0, |(mut decoder, _)| {
                    fill(&mut decoder, &mut inner).unwrap_or(0)
                });
            return Ok((inner_len == SNIFF_BYTES && looks_like_tar(&inner)).then_some(format));
        }
    }
    if is_iso(path)? {
        return Ok(Some(ArchiveFormat::Iso));
    }
    Ok(tar.then_some(ArchiveFormat::Tar))
}

pub fn open_reader(format: ArchiveFormat, path: &Path) -> Result<AnyReader, ReadError> {
    open_reader_with(
        format,
        path,
        &ArchiveLimits::default(),
        &ConversionCancellation::new(),
    )
}

pub fn open_reader_with(
    format: ArchiveFormat,
    path: &Path,
    limits: &ArchiveLimits,
    cancellation: &ConversionCancellation,
) -> Result<AnyReader, ReadError> {
    open_reader_named(format, path, path, limits, cancellation)
}

pub(crate) fn open_reader_named(
    format: ArchiveFormat,
    path: &Path,
    named: &Path,
    limits: &ArchiveLimits,
    cancellation: &ConversionCancellation,
) -> Result<AnyReader, ReadError> {
    Ok(match format {
        ArchiveFormat::Zip => AnyReader::Zip(Box::new(ZipReader::open(path)?)),
        ArchiveFormat::Tar => AnyReader::Tar(Box::new(TarReader::open(path, false)?)),
        ArchiveFormat::TarGz => tar_reader(path, Codec::Gzip, limits, cancellation)?,
        ArchiveFormat::TarZst => tar_reader(path, Codec::Zstd, limits, cancellation)?,
        ArchiveFormat::TarXz => tar_reader(path, Codec::Xz, limits, cancellation)?,
        ArchiveFormat::TarBz2 => tar_reader(path, Codec::Bzip2, limits, cancellation)?,
        ArchiveFormat::SevenZ => AnyReader::SevenZ(Box::new(SevenZReader::open(path, limits)?)),
        ArchiveFormat::Gzip => AnyReader::Gzip(Box::new(GzipReader::open(
            path,
            named,
            limits,
            cancellation,
        )?)),
        ArchiveFormat::Zstd => single_reader(Codec::Zstd, path, named, limits, cancellation)?,
        ArchiveFormat::Xz => single_reader(Codec::Xz, path, named, limits, cancellation)?,
        ArchiveFormat::Bzip2 => single_reader(Codec::Bzip2, path, named, limits, cancellation)?,
        ArchiveFormat::Lz4 => single_reader(Codec::Lz4, path, named, limits, cancellation)?,
        ArchiveFormat::Cab => AnyReader::Cab(Box::new(CabReader::open(path)?)),
        ArchiveFormat::Iso => AnyReader::Iso(Box::new(IsoReader::open(path)?)),
    })
}

fn tar_reader(
    path: &Path,
    codec: Codec,
    limits: &ArchiveLimits,
    cancellation: &ConversionCancellation,
) -> Result<AnyReader, ReadError> {
    Ok(AnyReader::Tar(Box::new(TarReader::open_filtered(
        path,
        Some(codec),
        limits,
        cancellation,
    )?)))
}

fn single_reader(
    codec: Codec,
    path: &Path,
    named: &Path,
    limits: &ArchiveLimits,
    cancellation: &ConversionCancellation,
) -> Result<AnyReader, ReadError> {
    Ok(AnyReader::Single(Box::new(CodecReader::open(
        codec,
        path,
        named,
        limits,
        cancellation,
    )?)))
}

pub fn writer(format: ArchiveFormat) -> Option<AnyWriter> {
    Some(match format {
        ArchiveFormat::Zip => AnyWriter::Zip(ZipWriter::new()),
        ArchiveFormat::Tar => AnyWriter::Tar(TarWriter::new(false)),
        ArchiveFormat::TarGz => AnyWriter::Tar(TarWriter::new(true)),
        ArchiveFormat::TarZst => AnyWriter::Tar(TarWriter::with_filter(Some(Codec::Zstd))),
        ArchiveFormat::TarXz => AnyWriter::Tar(TarWriter::with_filter(Some(Codec::Xz))),
        ArchiveFormat::TarBz2 => AnyWriter::Tar(TarWriter::with_filter(Some(Codec::Bzip2))),
        ArchiveFormat::SevenZ => AnyWriter::SevenZ(Box::default()),
        ArchiveFormat::Gzip => AnyWriter::Gzip(GzipWriter::new()),
        ArchiveFormat::Zstd => AnyWriter::Single(CodecWriter::new(Codec::Zstd)),
        ArchiveFormat::Xz => AnyWriter::Single(CodecWriter::new(Codec::Xz)),
        ArchiveFormat::Bzip2 => AnyWriter::Single(CodecWriter::new(Codec::Bzip2)),
        ArchiveFormat::Lz4 => AnyWriter::Single(CodecWriter::new(Codec::Lz4)),
        ArchiveFormat::Cab | ArchiveFormat::Iso => return None,
    })
}

impl EntryReader for AnyReader {
    fn container(&self) -> &ContainerInfo {
        match self {
            Self::Zip(reader) => reader.container(),
            Self::Tar(reader) => reader.container(),
            Self::SevenZ(reader) => reader.container(),
            Self::Gzip(reader) => reader.container(),
            Self::Single(reader) => reader.container(),
            Self::Cab(reader) => reader.container(),
            Self::Iso(reader) => reader.container(),
        }
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        match self {
            Self::Zip(reader) => reader.next_entry(),
            Self::Tar(reader) => reader.next_entry(),
            Self::SevenZ(reader) => reader.next_entry(),
            Self::Gzip(reader) => reader.next_entry(),
            Self::Single(reader) => reader.next_entry(),
            Self::Cab(reader) => reader.next_entry(),
            Self::Iso(reader) => reader.next_entry(),
        }
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        match self {
            Self::Zip(reader) => reader.read_body(buf),
            Self::Tar(reader) => reader.read_body(buf),
            Self::SevenZ(reader) => reader.read_body(buf),
            Self::Gzip(reader) => reader.read_body(buf),
            Self::Single(reader) => reader.read_body(buf),
            Self::Cab(reader) => reader.read_body(buf),
            Self::Iso(reader) => reader.read_body(buf),
        }
    }

    fn working_set_bytes(&self) -> usize {
        match self {
            Self::Zip(reader) => reader.working_set_bytes(),
            Self::Tar(reader) => reader.working_set_bytes(),
            Self::SevenZ(reader) => reader.working_set_bytes(),
            Self::Gzip(reader) => reader.working_set_bytes(),
            Self::Single(reader) => reader.working_set_bytes(),
            Self::Cab(reader) => reader.working_set_bytes(),
            Self::Iso(reader) => reader.working_set_bytes(),
        }
    }

    fn notes(&self) -> Vec<ArchiveNote> {
        match self {
            Self::Zip(reader) => reader.notes(),
            Self::Tar(reader) => reader.notes(),
            Self::SevenZ(reader) => reader.notes(),
            Self::Gzip(reader) => reader.notes(),
            Self::Single(reader) => reader.notes(),
            Self::Cab(reader) => reader.notes(),
            Self::Iso(reader) => reader.notes(),
        }
    }
}

impl EntryWriter for AnyWriter {
    fn caps(&self) -> &WriterCaps {
        match self {
            Self::Zip(writer) => writer.caps(),
            Self::Tar(writer) => writer.caps(),
            Self::SevenZ(writer) => writer.caps(),
            Self::Gzip(writer) => writer.caps(),
            Self::Single(writer) => writer.caps(),
        }
    }

    fn prepare(&mut self, level: Option<u32>) {
        match self {
            Self::Zip(writer) => writer.prepare(level),
            Self::Tar(writer) => writer.prepare(level),
            Self::SevenZ(writer) => writer.prepare(level),
            Self::Gzip(writer) => writer.prepare(level),
            Self::Single(writer) => writer.prepare(level),
        }
    }

    fn allot(&mut self, room: usize, jobs: usize, cancellation: &ConversionCancellation) {
        match self {
            Self::Zip(writer) => writer.allot(room, jobs, cancellation),
            Self::Tar(writer) => writer.allot(room, jobs, cancellation),
            Self::SevenZ(writer) => writer.allot(room, jobs, cancellation),
            Self::Gzip(writer) => writer.allot(room, jobs, cancellation),
            Self::Single(writer) => writer.allot(room, jobs, cancellation),
        }
    }

    fn begin(&mut self, sink: &mut dyn OutputSink, level: Option<u32>) -> io::Result<()> {
        match self {
            Self::Zip(writer) => writer.begin(sink, level),
            Self::Tar(writer) => writer.begin(sink, level),
            Self::SevenZ(writer) => writer.begin(sink, level),
            Self::Gzip(writer) => writer.begin(sink, level),
            Self::Single(writer) => writer.begin(sink, level),
        }
    }

    fn start_entry(&mut self, sink: &mut dyn OutputSink, entry: &Entry) -> io::Result<()> {
        match self {
            Self::Zip(writer) => writer.start_entry(sink, entry),
            Self::Tar(writer) => writer.start_entry(sink, entry),
            Self::SevenZ(writer) => writer.start_entry(sink, entry),
            Self::Gzip(writer) => writer.start_entry(sink, entry),
            Self::Single(writer) => writer.start_entry(sink, entry),
        }
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::Zip(writer) => writer.write_body(sink, bytes),
            Self::Tar(writer) => writer.write_body(sink, bytes),
            Self::SevenZ(writer) => writer.write_body(sink, bytes),
            Self::Gzip(writer) => writer.write_body(sink, bytes),
            Self::Single(writer) => writer.write_body(sink, bytes),
        }
    }

    fn finish_entry(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        match self {
            Self::Zip(writer) => writer.finish_entry(sink),
            Self::Tar(writer) => writer.finish_entry(sink),
            Self::SevenZ(writer) => writer.finish_entry(sink),
            Self::Gzip(writer) => writer.finish_entry(sink),
            Self::Single(writer) => writer.finish_entry(sink),
        }
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        match self {
            Self::Zip(writer) => writer.finish(sink),
            Self::Tar(writer) => writer.finish(sink),
            Self::SevenZ(writer) => writer.finish(sink),
            Self::Gzip(writer) => writer.finish(sink),
            Self::Single(writer) => writer.finish(sink),
        }
    }

    fn working_set_bytes(&self) -> usize {
        match self {
            Self::Zip(writer) => writer.working_set_bytes(),
            Self::Tar(writer) => writer.working_set_bytes(),
            Self::SevenZ(writer) => writer.working_set_bytes(),
            Self::Gzip(writer) => writer.working_set_bytes(),
            Self::Single(writer) => writer.working_set_bytes(),
        }
    }
}
