use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use super::fixed_width::FixedWidthRecords;
use super::{encoding, guard, transcode, TextReader};
use crate::format::{Compression, FixedWidths, InputEncoding, InputFormat};
use crate::{Detail, IqlebError};

const HEAD_BYTES: usize = 1024;

#[derive(Clone)]
pub(crate) enum TextSource {
    Json,
    Delimited(Option<InputEncoding>),
    FixedWidth(Option<InputEncoding>, Arc<FixedWidths>),
}

impl TextSource {
    pub(crate) fn is_delimited(&self) -> bool {
        !matches!(self, TextSource::Json)
    }

    fn declared(&self) -> Option<Option<InputEncoding>> {
        match self {
            TextSource::Json => None,
            TextSource::Delimited(declared) | TextSource::FixedWidth(declared, _) => {
                Some(*declared)
            }
        }
    }
}

struct Decoding {
    transcode: Option<InputEncoding>,
    skip: usize,
}

fn conflict(declared: InputEncoding, found: InputEncoding) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        encoding::EncodingConflict { declared, found },
    )
}

fn decoding_for(head: &[u8], source: &TextSource) -> std::io::Result<Decoding> {
    let mark = encoding::detect_byte_order_mark(head);
    let utf16 = mark.as_ref().and_then(encoding::ByteOrderMark::supported);
    let found = match (head.starts_with(&[0xEF, 0xBB, 0xBF]), utf16) {
        (true, _) => Some((InputEncoding::Utf8, 3)),
        (false, Some(utf16)) => Some((utf16, 2)),
        (false, None) => None,
    };
    let plain = |skip| Decoding {
        transcode: None,
        skip,
    };
    let Some(declared) = source.declared() else {
        return match (mark, found) {
            (Some(mark), _) => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, mark)),
            (None, Some((_, skip))) => Ok(plain(skip)),
            (None, None) => match encoding::detect_json_utf16_by_first_unit(head)
                .or_else(|| encoding::detect_undeclared_utf16(head))
                .or_else(|| encoding::detect_undeclared_utf32(head))
            {
                Some(undeclared) => Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    undeclared,
                )),
                None => Ok(plain(0)),
            },
        };
    };
    if let (Some(mark), None) = (mark, found) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, mark));
    }
    if let (None | Some(InputEncoding::Utf8 | InputEncoding::Windows1252), None, Some(utf16)) =
        (declared, found, encoding::detect_undeclared_utf16(head))
    {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, utf16));
    }
    if let (Some(declared), None) = (declared, found) {
        if let Some(single) = encoding::detect_single_byte_text(declared, head) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, single));
        }
    }
    match (declared, found) {
        (None, Some((InputEncoding::Utf8, skip))) => Ok(plain(skip)),
        (None, Some((utf16, skip))) => Ok(Decoding {
            transcode: Some(utf16),
            skip,
        }),
        (None, None) | (Some(InputEncoding::Utf8), None) => Ok(plain(0)),
        (Some(declared), Some((found, skip))) if declared == found => Ok(Decoding {
            transcode: (declared != InputEncoding::Utf8).then_some(declared),
            skip,
        }),
        (Some(declared), Some((found, _))) => Err(conflict(declared, found)),
        (Some(declared), None) => Ok(Decoding {
            transcode: Some(declared),
            skip: 0,
        }),
    }
}

pub(crate) fn transcodes(path: &Path, encoding: Option<InputEncoding>) -> bool {
    transcoding(path, encoding).is_some()
}

pub(crate) fn transcoding(path: &Path, encoding: Option<InputEncoding>) -> Option<InputEncoding> {
    let file = File::open(path).ok()?;
    let compressed_len = super::decompress::len_on_disk(&file);
    let trip = guard::ExpansionTrip::default();
    let mut reader = super::decompress::decompress(
        Compression::from_path(path),
        file,
        compressed_len,
        path,
        &trip,
    )
    .ok()?;
    let mut head = [0u8; HEAD_BYTES];
    let n = read_up_to(&mut reader, &mut head).ok()?;
    decoding_for(&head[..n], &TextSource::Delimited(encoding))
        .ok()?
        .transcode
}

fn file_tail(path: &Path) -> (Vec<u8>, u64) {
    let read = || -> std::io::Result<(Vec<u8>, u64)> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(256)))?;
        let mut tail = Vec::new();
        file.take(256).read_to_end(&mut tail)?;
        Ok((tail, len))
    };
    read().unwrap_or_default()
}

pub(crate) fn refuse_other_columnar(path: &Path, own: InputFormat) -> Result<(), IqlebError> {
    let expected = match own {
        InputFormat::Parquet => "Parquet",
        InputFormat::Arrow => "Arrow IPC (Feather)",
        InputFormat::Orc => "ORC file",
        InputFormat::Avro => "an Avro object container file",
        _ => return Ok(()),
    };
    let mut head = [0u8; 1024];
    let Ok(n) = File::open(path).and_then(|mut file| read_up_to(&mut file, &mut head)) else {
        return Ok(());
    };
    match encoding::detect_binary_format(&head[..n], || file_tail(path)) {
        Some(found) if found.columnar.is_some_and(|actual| actual != own) => {
            Err(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::name(expected),
                detail: Detail::read_refused(found),
            })
        }
        _ => Ok(()),
    }
}

pub(super) fn skip_bom(
    mut reader: Box<dyn Read + Send>,
    source: &TextSource,
    path: &Path,
    trip: &guard::ExpansionTrip,
) -> std::io::Result<TextReader> {
    let mut head = [0u8; HEAD_BYTES];
    let n = read_up_to(&mut reader, &mut head)?;
    if !Compression::from_path(path).is_compressed() {
        if let Some(format) = encoding::detect_binary_format(&head[..n], || file_tail(path)) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format));
        }
    }
    if !matches!(source.declared(), Some(Some(declared)) if declared != InputEncoding::Utf8) {
        if let Some(found) = encoding::detect_unannounced_compression(&head[..n], path) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, found));
        }
    }
    let decoding = decoding_for(&head[..n], source)?;
    let rest = Cursor::new(head[decoding.skip.min(n)..n].to_vec()).chain(reader);
    let text: TextReader = match decoding.transcode {
        Some(encoding) => Box::new(BufReader::new(transcode::Transcoder::new(
            rest,
            encoding,
            path,
            trip.clone(),
            decoding.skip as u64,
        ))),
        None => Box::new(BufReader::new(rest)),
    };
    Ok(match source {
        TextSource::FixedWidth(_, layout) => {
            Box::new(BufReader::new(FixedWidthRecords::new(text, layout.clone())))
        }
        _ => text,
    })
}

fn read_up_to(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}
