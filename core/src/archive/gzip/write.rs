use std::io::{self, Write};

use flate2::write::GzEncoder;
use flate2::{Compression, GzBuilder};

use crate::archive::entry::{Entry, TimeResolution};
use crate::archive::pipeline::{EntryWriter, WriterCaps};
use crate::archive::OutputSink;

const DEFAULT_LEVEL: u32 = 6;
const WORKING_BYTES: usize = 320 * 1024;

pub struct GzipWriter {
    caps: WriterCaps,
    level: u32,
    encoder: Option<GzEncoder<Vec<u8>>>,
}

impl Default for GzipWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl GzipWriter {
    pub fn new() -> Self {
        Self {
            caps: WriterCaps {
                format: "GZIP",
                time: TimeResolution::Seconds,
                time_range: (0, i64::from(u32::MAX)),
                modes: false,
                owners: false,
                xattrs: false,
                symlinks: false,
                levels: Some((0, 9)),
                stores: false,
                single_entry: true,
            },
            level: DEFAULT_LEVEL,
            encoder: None,
        }
    }
}

impl EntryWriter for GzipWriter {
    fn caps(&self) -> &WriterCaps {
        &self.caps
    }

    fn prepare(&mut self, level: Option<u32>) {
        self.level = level.unwrap_or(DEFAULT_LEVEL);
        self.caps.stores = self.level == 0;
    }

    fn begin(&mut self, _sink: &mut dyn OutputSink, level: Option<u32>) -> io::Result<()> {
        self.prepare(level);
        Ok(())
    }

    fn start_entry(&mut self, _sink: &mut dyn OutputSink, entry: &Entry) -> io::Result<()> {
        let name = entry
            .name
            .rsplit(|byte| *byte == b'/')
            .next()
            .unwrap_or_default();
        let mtime = entry.modified.map_or(0, |time| time.seconds as u32);
        let mut builder = GzBuilder::new().mtime(mtime);
        if !name.is_empty() {
            builder = builder.filename(name);
        }
        self.encoder = Some(builder.write(Vec::new(), Compression::new(self.level)));
        Ok(())
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        let encoder = self
            .encoder
            .as_mut()
            .ok_or_else(|| crate::error::ours_io("a GZIP file needs its one entry first"))?;
        encoder.write_all(bytes)?;
        let pending = encoder.get_mut();
        sink.write_all(pending)?;
        pending.clear();
        Ok(())
    }

    fn finish_entry(&mut self, _sink: &mut dyn OutputSink) -> io::Result<()> {
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        let encoder = self
            .encoder
            .take()
            .ok_or_else(|| crate::error::ours_io("a GZIP file needs its one entry first"))?;
        sink.write_all(&encoder.finish()?)
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES
    }
}
