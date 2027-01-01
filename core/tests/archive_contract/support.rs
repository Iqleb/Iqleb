use std::io::Error;
use std::path::{Path, PathBuf};

use iqleb_core::archive::{
    repack, ArchiveError, ArchiveLimits, ArchiveOptions, ArchiveReport, ArchiveRequest,
    ContainerInfo, Entry, EntryKind, EntryReader, EntryWriter, OutputSink, ReadError,
    TimeResolution, WriterCaps,
};
use iqleb_core::ConversionCancellation;

pub const PIECE_BYTES: usize = 7_000;

pub struct TestReader {
    pub info: ContainerInfo,
    pub entries: Vec<(Entry, Vec<u8>)>,
    pub working_set: usize,
    pub extra_body: usize,
    next: usize,
    body: Vec<u8>,
    offset: usize,
}

impl TestReader {
    pub fn new(format: &'static str, entries: Vec<(Entry, Vec<u8>)>) -> Self {
        Self {
            info: ContainerInfo::new(format),
            entries,
            working_set: 0,
            extra_body: 0,
            next: 0,
            body: Vec::new(),
            offset: 0,
        }
    }
}

impl EntryReader for TestReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        let Some((entry, body)) = self.entries.get(self.next).cloned() else {
            return Ok(None);
        };
        self.next += 1;
        self.body = body;
        self.body.extend(std::iter::repeat_n(b'+', self.extra_body));
        self.offset = 0;
        if let EntryKind::Hardlink { target } = &entry.kind {
            let source = self
                .entries
                .iter()
                .find(|(earlier, _)| &earlier.name == target);
            self.body = source.map(|(_, body)| body.clone()).unwrap_or_default();
        }
        Ok(Some(entry))
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        let end = self
            .body
            .len()
            .min(self.offset + PIECE_BYTES.min(buf.len()));
        let read = end - self.offset;
        buf[..read].copy_from_slice(&self.body[self.offset..end]);
        self.offset = end;
        Ok(read)
    }

    fn working_set_bytes(&self) -> usize {
        self.working_set
    }
}

pub struct TestWriter {
    pub caps: WriterCaps,
    pub fail_after_bodies: Option<usize>,
    bodies: usize,
}

pub fn caps(format: &'static str) -> WriterCaps {
    WriterCaps {
        format,
        time: TimeResolution::Nanos,
        time_range: (i64::MIN, i64::MAX),
        modes: true,
        owners: true,
        xattrs: true,
        symlinks: true,
        levels: Some((0, 9)),
        stores: false,
        single_entry: false,
    }
}

impl TestWriter {
    pub fn new(caps: WriterCaps) -> Self {
        Self {
            caps,
            fail_after_bodies: None,
            bodies: 0,
        }
    }
}

impl EntryWriter for TestWriter {
    fn caps(&self) -> &WriterCaps {
        &self.caps
    }

    fn begin(&mut self, sink: &mut dyn OutputSink, level: Option<u32>) -> std::io::Result<()> {
        writeln!(sink, "IQAR {} level {level:?}", self.caps.format)
    }

    fn start_entry(&mut self, sink: &mut dyn OutputSink, entry: &Entry) -> std::io::Result<()> {
        sink.write_all(b"\"")?;
        sink.write_all(&entry.name)?;
        writeln!(
            sink,
            "\" {:?} {} {:?} {:?} {:?} {:?}",
            entry.kind, entry.size, entry.modified, entry.mode, entry.owner, entry.xattrs
        )
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> std::io::Result<()> {
        self.bodies += 1;
        if self
            .fail_after_bodies
            .is_some_and(|limit| self.bodies > limit)
        {
            return Err(Error::other("test writer failed"));
        }
        sink.write_all(bytes)
    }

    fn finish_entry(&mut self, sink: &mut dyn OutputSink) -> std::io::Result<()> {
        writeln!(sink)
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> std::io::Result<()> {
        writeln!(sink, "END")
    }

    fn working_set_bytes(&self) -> usize {
        0
    }
}

pub fn file(name: &str, body: &[u8]) -> (Entry, Vec<u8>) {
    (
        Entry::new(name, EntryKind::File, body.len() as u64),
        body.to_vec(),
    )
}

pub fn directory(name: &str) -> (Entry, Vec<u8>) {
    (Entry::new(name, EntryKind::Directory, 0), Vec::new())
}

pub fn input_in(dir: &Path) -> PathBuf {
    let input = dir.join("in.zip");
    std::fs::write(&input, b"source archive bytes").unwrap();
    input
}

pub fn run_with(
    input: &Path,
    output: &Path,
    reader: &mut TestReader,
    writer: &mut TestWriter,
    options: &ArchiveOptions,
    limits: &ArchiveLimits,
) -> Result<ArchiveReport, ArchiveError> {
    let cancellation = ConversionCancellation::new();
    let request = ArchiveRequest::new(input, output, options, limits, &cancellation);
    repack(&request, reader, writer, |_| {})
}

pub fn run(entries: Vec<(Entry, Vec<u8>)>) -> Result<(ArchiveReport, Vec<u8>), ArchiveError> {
    run_into(entries, caps("tar"))
}

pub fn run_into(
    entries: Vec<(Entry, Vec<u8>)>,
    caps: WriterCaps,
) -> Result<(ArchiveReport, Vec<u8>), ArchiveError> {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let report = run_with(
        &input,
        &output,
        &mut TestReader::new("7z", entries),
        &mut TestWriter::new(caps),
        &ArchiveOptions::default(),
        &ArchiveLimits::default(),
    )?;
    Ok((report, std::fs::read(&output).unwrap()))
}

pub fn refusal_kind(entries: Vec<(Entry, Vec<u8>)>) -> &'static str {
    run(entries).unwrap_err().kind()
}

pub fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}
