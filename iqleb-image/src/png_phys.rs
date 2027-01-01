use std::io::{self, Write};

use crate::png_exif::crc32;
use crate::Resolution;

const SIGNATURE_AND_IHDR_LEN: usize = 33;

pub(crate) struct PhysWriter<W> {
    inner: W,
    chunk: Option<[u8; 21]>,
    written: usize,
}

impl<W: Write> PhysWriter<W> {
    pub(crate) fn new(inner: W, resolution: Option<Resolution>) -> Self {
        PhysWriter {
            inner,
            chunk: resolution.map(phys_chunk),
            written: 0,
        }
    }
}

fn phys_chunk(resolution: Resolution) -> [u8; 21] {
    let (x, y) = resolution.per_metre();
    let mut chunk = [0u8; 21];
    chunk[..4].copy_from_slice(&9u32.to_be_bytes());
    chunk[4..8].copy_from_slice(b"pHYs");
    chunk[8..12].copy_from_slice(&x.to_be_bytes());
    chunk[12..16].copy_from_slice(&y.to_be_bytes());
    chunk[16] = 1;
    let crc = crc32(&chunk[4..17]);
    chunk[17..].copy_from_slice(&crc.to_be_bytes());
    chunk
}

impl<W: Write> Write for PhysWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let remaining = SIGNATURE_AND_IHDR_LEN.saturating_sub(self.written);
        match self.chunk {
            Some(chunk) if buf.len() >= remaining => {
                self.inner.write_all(&buf[..remaining])?;
                self.inner.write_all(&chunk)?;
                self.inner.write_all(&buf[remaining..])?;
                self.chunk = None;
            }
            _ => self.inner.write_all(buf)?,
        }
        self.written = self.written.saturating_add(buf.len());
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
