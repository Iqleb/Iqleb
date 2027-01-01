use std::fs::File;
use std::io::{BufWriter, Write};

use crate::format::Compression;
use crate::IqlebError;

use super::Destination;

const XZ_LEVEL: u32 = 6;

pub(crate) fn write(
    dest: Destination<'_>,
    write: impl FnOnce(&mut dyn Write) -> Result<(), IqlebError>,
) -> Result<(), IqlebError> {
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    match Compression::from_path(dest.display) {
        Compression::None => {
            let mut out = BufWriter::new(file);
            write(&mut out)?;
            flush(&mut out, dest)
        }
        Compression::Gzip => {
            let mut out =
                flate2::write::GzEncoder::new(BufWriter::new(file), flate2::Compression::default());
            write(&mut out)?;
            let mut out = out
                .finish()
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
            flush(&mut out, dest)
        }
        Compression::Zstd => {
            let mut out = zstd::stream::write::Encoder::new(BufWriter::new(file), 0)
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
            write(&mut out)?;
            let mut out = out
                .finish()
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
            flush(&mut out, dest)
        }
        Compression::Bzip2 => {
            let mut out =
                bzip2::write::BzEncoder::new(BufWriter::new(file), bzip2::Compression::default());
            write(&mut out)?;
            let mut out = out
                .finish()
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
            flush(&mut out, dest)
        }
        Compression::Xz => {
            let mut out = liblzma::write::XzEncoder::new(BufWriter::new(file), XZ_LEVEL);
            write(&mut out)?;
            let mut out = out
                .finish()
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
            flush(&mut out, dest)
        }
        Compression::Lzma => {
            let options = liblzma::stream::LzmaOptions::new_preset(XZ_LEVEL)
                .map_err(|e| IqlebError::write_foreign(dest.display, xz_error(e)))?;
            let stream = liblzma::stream::Stream::new_lzma_encoder(&options)
                .map_err(|e| IqlebError::write_foreign(dest.display, xz_error(e)))?;
            let encoder = liblzma::write::XzEncoder::new_stream(BufWriter::new(file), stream);
            let mut out = NoMidStreamFlush(encoder);
            write(&mut out)?;
            let mut out = out
                .0
                .finish()
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
            flush(&mut out, dest)
        }
    }
}

fn flush(out: &mut BufWriter<File>, dest: Destination<'_>) -> Result<(), IqlebError> {
    out.flush()
        .map_err(|e| IqlebError::write_foreign(dest.display, e))
}

fn xz_error(error: liblzma::stream::Error) -> std::io::Error {
    std::io::Error::other(error.to_string())
}

struct NoMidStreamFlush<W: Write>(W);

impl<W: Write> Write for NoMidStreamFlush<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::path::Path;

    fn write_to_full_device(name: &str) -> IqlebError {
        let dest = Destination {
            path: Path::new("/dev/full"),
            display: Path::new(name),
        };
        write(dest, |out| {
            out.write_all(b"row\n")
                .map_err(|e| IqlebError::write_foreign(dest.display, e))
        })
        .unwrap_err()
    }

    #[test]
    fn a_full_device_is_a_write_failure_for_every_compression() {
        for name in [
            "a.jsonl",
            "a.jsonl.gz",
            "a.jsonl.zst",
            "a.jsonl.bz2",
            "a.jsonl.xz",
            "a.jsonl.lzma",
        ] {
            let error = write_to_full_device(name);
            assert_eq!(error.kind(), "write-failed", "{name}: {error}");
            assert!(error.to_string().contains(name), "{error}");
        }
    }
}
