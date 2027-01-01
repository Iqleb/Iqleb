use std::fs::File;
use std::io::Read;
#[cfg(test)]
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub(super) fn read_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<usize> {
    loop {
        #[cfg(unix)]
        let read = std::os::unix::fs::FileExt::read_at(file, buf, offset);
        #[cfg(windows)]
        let read = std::os::windows::fs::FileExt::seek_read(file, buf, offset);
        match read {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

pub(crate) struct RangeReader {
    pub(super) file: Arc<File>,
    pub(super) position: u64,
    pub(super) end: u64,
    pub(super) short: Arc<AtomicBool>,
}

impl Read for RangeReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let wanted = usize::try_from(self.end - self.position)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        if wanted == 0 {
            return Ok(0);
        }
        match read_at(&self.file, &mut buf[..wanted], self.position)? {
            0 => {
                self.short.store(true, Ordering::Relaxed);
                Err(std::io::ErrorKind::UnexpectedEof.into())
            }
            n => {
                self.position += n as u64;
                Ok(n)
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn range_reader(path: &Path, start: u64, end: u64) -> RangeReader {
    RangeReader {
        file: Arc::new(File::open(path).unwrap()),
        position: start,
        end,
        short: Arc::new(AtomicBool::new(false)),
    }
}
