use std::io;

use crate::archive::codec::{Codec, Encoder};
use crate::archive::entry::{Entry, TimeResolution};
use crate::archive::pipeline::{EntryWriter, WriterCaps};
use crate::archive::OutputSink;

pub struct CodecWriter {
    codec: Codec,
    caps: WriterCaps,
    level: u32,
    encoder: Option<Encoder>,
}

impl CodecWriter {
    pub fn new(codec: Codec) -> Self {
        Self {
            codec,
            caps: WriterCaps {
                format: codec.format(),
                time: TimeResolution::Seconds,
                time_range: (0, 0),
                modes: false,
                owners: false,
                xattrs: false,
                symlinks: false,
                levels: codec.levels(),
                stores: false,
                single_entry: true,
            },
            level: codec.default_level(),
            encoder: None,
        }
    }
}

impl EntryWriter for CodecWriter {
    fn caps(&self) -> &WriterCaps {
        &self.caps
    }

    fn prepare(&mut self, level: Option<u32>) {
        self.level = level.unwrap_or(self.codec.default_level());
    }

    fn begin(&mut self, _sink: &mut dyn OutputSink, level: Option<u32>) -> io::Result<()> {
        self.level = level.unwrap_or(self.codec.default_level());
        Ok(())
    }

    fn start_entry(&mut self, _sink: &mut dyn OutputSink, _entry: &Entry) -> io::Result<()> {
        self.encoder = Some(Encoder::new(self.codec, self.level)?);
        Ok(())
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        self.encoder
            .as_mut()
            .ok_or_else(|| crate::error::ours_io("a compressed file needs its one entry first"))?
            .emit(sink, bytes)
    }

    fn finish_entry(&mut self, _sink: &mut dyn OutputSink) -> io::Result<()> {
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        self.encoder
            .take()
            .ok_or_else(|| crate::error::ours_io("a compressed file needs its one entry first"))?
            .finish(sink)
    }

    fn working_set_bytes(&self) -> usize {
        self.codec.encoder_bytes(self.level)
    }
}
