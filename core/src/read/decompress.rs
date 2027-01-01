use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::{decoder_limit, guard, members};
use crate::format::Compression;

pub(crate) struct CountingReader<R> {
    pub(super) inner: R,
    pub(super) count: Arc<AtomicU64>,
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

pub(super) struct LimitedReader<R> {
    pub(super) inner: R,
    pub(super) decoded: u64,
    pub(super) limit: u64,
    pub(super) path: PathBuf,
    pub(super) trip: guard::ExpansionTrip,
}

impl<R: Read> Read for LimitedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.decoded = self.decoded.saturating_add(n as u64);
        if self.decoded > self.limit {
            return Err(self.trip.raise(&self.path, self.decoded, self.limit));
        }
        Ok(n)
    }
}

struct Recording<R> {
    inner: R,
    codec: &'static str,
    path: PathBuf,
    trip: guard::ExpansionTrip,
}

impl<R: Read> Read for Recording<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner
            .read(buf)
            .inspect_err(|error| self.trip.record_failure(&self.path, self.codec, error))
    }
}

pub(super) fn decompress(
    compression: Compression,
    reader: impl Read + Send + 'static,
    compressed_len: u64,
    path: &Path,
    trip: &guard::ExpansionTrip,
) -> std::io::Result<Box<dyn Read + Send>> {
    let compression = if compressed_len == 0 {
        Compression::None
    } else {
        compression
    };
    let codec_name = match compression {
        Compression::None => "",
        Compression::Gzip => "gzip",
        Compression::Zstd => "zstd",
        Compression::Bzip2 => "bzip2",
        Compression::Xz => "xz",
        Compression::Lzma => "lzma",
    };
    let decoded: Box<dyn Read + Send> = match compression {
        Compression::None => return Ok(Box::new(reader)),
        Compression::Gzip => Box::new(members::Members::<_, flate2::bufread::GzDecoder<_>>::new(
            BufReader::new(reader),
            path,
            trip.clone(),
        )),
        Compression::Zstd => {
            let mut decoder = zstd::stream::read::Decoder::new(reader)?;
            decoder.window_log_max(guard::ZSTD_MAX_WINDOW_LOG)?;
            Box::new(decoder_limit::Watched::new(
                decoder,
                decoder_limit::Codec::Zstd,
                path,
                trip,
            ))
        }
        Compression::Bzip2 => Box::new(members::Members::<_, bzip2::bufread::BzDecoder<_>>::new(
            BufReader::new(reader),
            path,
            trip.clone(),
        )),
        Compression::Xz => {
            let stream = liblzma::stream::Stream::new_stream_decoder(
                guard::XZ_LZMA_MAX_MEMORY,
                liblzma::stream::CONCATENATED,
            )
            .map_err(xz_error)?;
            Box::new(decoder_limit::Watched::new(
                liblzma::read::XzDecoder::new_stream(reader, stream),
                decoder_limit::Codec::Xz,
                path,
                trip,
            ))
        }
        Compression::Lzma => {
            let stream = liblzma::stream::Stream::new_lzma_decoder(guard::XZ_LZMA_MAX_MEMORY)
                .map_err(xz_error)?;
            Box::new(decoder_limit::Watched::new(
                liblzma::read::XzDecoder::new_stream(reader, stream),
                decoder_limit::Codec::Lzma,
                path,
                trip,
            ))
        }
    };
    Ok(Box::new(Recording {
        inner: decoded,
        codec: codec_name,
        path: path.to_path_buf(),
        trip: trip.clone(),
    }))
}

fn xz_error(error: liblzma::stream::Error) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string())
}

pub(super) fn cap_expansion(
    path: &Path,
    compressed_len: u64,
    decoded: Box<dyn Read + Send>,
    trip: guard::ExpansionTrip,
) -> Box<dyn Read + Send> {
    if !Compression::from_path(path).is_compressed() {
        return decoded;
    }
    let capped = LimitedReader {
        inner: decoded,
        decoded: 0,
        limit: guard::expansion_ceiling(compressed_len),
        path: path.to_path_buf(),
        trip,
    };
    Box::new(capped)
}

pub(super) fn len_on_disk(file: &File) -> u64 {
    file.metadata().map(|m| m.len()).unwrap_or(0)
}
