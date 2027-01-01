use parquet::basic::Compression;

enum Codec {
    Stored,
    Snappy(Box<snap::raw::Encoder>),
    Zstd(zstd::bulk::Compressor<'static>),
}

pub(super) struct Compressor {
    codec: Codec,
    compression: Compression,
    scratch: Vec<u8>,
}

impl Compressor {
    pub(super) fn new(compression: Compression) -> Option<Self> {
        let codec = match compression {
            Compression::UNCOMPRESSED => Codec::Stored,
            Compression::SNAPPY => Codec::Snappy(Box::new(snap::raw::Encoder::new())),
            Compression::ZSTD(level) => {
                Codec::Zstd(zstd::bulk::Compressor::new(level.compression_level()).ok()?)
            }
            _ => return None,
        };
        Some(Self {
            codec,
            compression,
            scratch: Vec::new(),
        })
    }

    pub(super) fn compression(&self) -> Compression {
        self.compression
    }

    pub(super) fn append(&mut self, input: &[u8], out: &mut Vec<u8>) -> Option<bool> {
        let bytes = match &self.codec {
            Codec::Stored => 0,
            Codec::Snappy(_) => snap::raw::max_compress_len(input.len()),
            Codec::Zstd(_) => zstd::zstd_safe::compress_bound(input.len()),
        };
        if self.scratch.len() < bytes {
            self.scratch.resize(bytes, 0);
        }
        let written = match &mut self.codec {
            Codec::Stored => {
                out.extend_from_slice(input);
                return Some(false);
            }
            Codec::Snappy(encoder) => encoder.compress(input, &mut self.scratch).ok()?,
            Codec::Zstd(encoder) => encoder
                .compress_to_buffer(input, self.scratch.as_mut_slice())
                .ok()?,
        };
        out.extend_from_slice(&self.scratch[..written]);
        Some(true)
    }
}
