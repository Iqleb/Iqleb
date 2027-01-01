use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::Path;
use std::process::{Command, Stdio};

use iqleb_core::archive::{Codec, CodecWriter, Entry, EntryKind, EntryWriter, GzipWriter};

const CHUNK_BYTES: usize = 1 << 20;

#[derive(Clone, Copy)]
pub(crate) enum Stream {
    Gzip,
    Zstd,
}

impl Stream {
    fn host(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Gzip => ("gzip", &["-n", "-6", "-c"]),
            Self::Zstd => ("zstd", &["-3", "-T1", "--no-progress", "-c"]),
        }
    }

    fn fallback(self) -> (Box<dyn EntryWriter>, u32) {
        match self {
            Self::Gzip => (Box::new(GzipWriter::new()), 6),
            Self::Zstd => (Box::new(CodecWriter::new(Codec::Zstd)), 3),
        }
    }
}

pub(crate) fn compress(source: &Path, target: &Path, stream: Stream) -> io::Result<String> {
    let (program, args) = stream.host();
    let spawned = Command::new(program)
        .args(args)
        .stdin(File::open(source)?)
        .stdout(File::create(target)?)
        .stderr(Stdio::inherit())
        .status();
    match spawned {
        Ok(status) if status.success() => Ok(format!("host {program}")),
        Ok(status) => Err(io::Error::other(format!("{program} exited with {status}"))),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            in_process(source, target, stream)?;
            Ok(format!("iqleb-core {program} codec"))
        }
        Err(error) => Err(error),
    }
}

fn in_process(source: &Path, target: &Path, stream: Stream) -> io::Result<()> {
    let (mut writer, level) = stream.fallback();
    let mut input = File::open(source)?;
    let mut sink = File::create(target)?;
    let size = input.metadata()?.len();
    writer.begin(&mut sink, Some(level))?;
    writer.start_entry(&mut sink, &Entry::new(Vec::new(), EntryKind::File, size))?;
    let mut chunk = vec![0; CHUNK_BYTES];
    loop {
        let read = input.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        writer.write_body(&mut sink, &chunk[..read])?;
    }
    writer.finish_entry(&mut sink)?;
    writer.finish(&mut sink)
}
