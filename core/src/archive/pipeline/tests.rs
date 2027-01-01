use super::{
    read_failure, repack, write_failure, ArchiveOptions, ArchiveRequest, EntryReader, EntryWriter,
    WriterCaps, CHUNK_BYTES,
};
use crate::archive::{
    ArchiveLimits, ContainerInfo, Entry, EntryKind, OutputSink, ReadError, SevenZWriter,
};
use crate::cancel::ConversionCancellation;
use crate::IqlebError;
use std::path::Path;

fn tag(error: &IqlebError) -> Option<String> {
    error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value)
}

#[test]
fn a_damaged_or_unsupported_archive_is_tagged_as_ours() {
    for error in [
        ReadError::Damaged("it has no end-of-central-directory record".into()),
        ReadError::Unsupported("it holds no entries".into()),
    ] {
        let failure = read_failure(Path::new("a.zip"), error);
        assert_eq!(tag(&failure).as_deref(), Some("read-refused"), "{failure}");
    }
}

#[test]
fn an_operating_system_read_error_keeps_its_own_kind() {
    let failure = read_failure(
        Path::new("a.zip"),
        ReadError::Io(std::io::Error::from_raw_os_error(5)),
    );
    assert!(matches!(failure, IqlebError::Io { .. }), "{failure}");
}

#[test]
fn an_archive_writer_sentence_is_tagged_as_ours() {
    let failure = write_failure(
        Path::new("o.7z"),
        crate::error::ours_io("7z cannot hold this entry kind"),
    );
    assert_eq!(
        tag(&failure).as_deref(),
        Some("output-refused"),
        "{failure}"
    );
    assert!(failure
        .to_string()
        .contains("7z cannot hold this entry kind"));
}

#[test]
fn an_operating_system_or_library_write_error_stays_foreign() {
    for error in [
        std::io::Error::from_raw_os_error(28),
        std::io::Error::other("lzma data error"),
    ] {
        let failure = write_failure(Path::new("o.7z"), error);
        assert_eq!(tag(&failure).as_deref(), Some("foreign"), "{failure}");
    }
}

struct OneFile(ContainerInfo, bool);

impl EntryReader for OneFile {
    fn container(&self) -> &ContainerInfo {
        &self.0
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        let first = !std::mem::replace(&mut self.1, true);
        Ok(first.then(|| Entry::new("a", EntryKind::File, 1)))
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        buf[0] = 1;
        Ok(1)
    }

    fn working_set_bytes(&self) -> usize {
        0
    }
}

struct StoppedWriter(SevenZWriter, ConversionCancellation, Vec<(usize, usize)>);

impl EntryWriter for StoppedWriter {
    fn caps(&self) -> &WriterCaps {
        self.0.caps()
    }

    fn allot(&mut self, room: usize, jobs: usize, _: &ConversionCancellation) {
        self.2.push((room, jobs));
    }

    fn begin(&mut self, _: &mut dyn OutputSink, _: Option<u32>) -> std::io::Result<()> {
        Ok(())
    }

    fn start_entry(&mut self, _: &mut dyn OutputSink, _: &Entry) -> std::io::Result<()> {
        Ok(())
    }

    fn write_body(&mut self, _: &mut dyn OutputSink, _: &[u8]) -> std::io::Result<()> {
        self.1.cancel();
        Err(std::io::Error::other("the packing was stopped"))
    }

    fn finish_entry(&mut self, _: &mut dyn OutputSink) -> std::io::Result<()> {
        Ok(())
    }

    fn finish(&mut self, _: &mut dyn OutputSink) -> std::io::Result<()> {
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        0
    }
}

#[test]
fn a_writer_that_stops_because_of_a_cancellation_reports_it_as_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    std::fs::write(&input, b"source").unwrap();
    let cancellation = ConversionCancellation::new();
    let mut writer = StoppedWriter(SevenZWriter::new(), cancellation.clone(), Vec::new());
    let limits = ArchiveLimits {
        memory_bytes: Some(CHUNK_BYTES + 5000),
        ..ArchiveLimits::default()
    };
    let error = repack(
        &ArchiveRequest::new(
            &input,
            &dir.path().join("out.7z"),
            &ArchiveOptions::default(),
            &limits,
            &cancellation,
        ),
        &mut OneFile(ContainerInfo::new("ZIP"), false),
        &mut writer,
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    let [(before, _), (after, jobs)] = writer.2[..] else {
        panic!("{:?}", writer.2);
    };
    assert_eq!(before, 5000);
    assert!(after < before, "the seen name is charged");
    assert!(jobs >= 1);
}

#[test]
fn memory_charges_check_each_request_and_keep_the_largest_even_on_refusal() {
    let path = Path::new("source");
    let mut ledger = super::Ledger {
        budget: 10,
        peak: 0,
    };
    for bytes in [6, 6, 10] {
        ledger.charge(path, bytes).unwrap();
        assert_eq!(ledger.peak, bytes);
    }
    assert_eq!(
        ledger.charge(path, 11),
        Err(super::Refusal::Memory {
            path: "source".into(),
            bytes: 11,
            budget: 10,
        })
    );
    assert_eq!(ledger.peak, 11);
    ledger.charge(path, 2).unwrap();
    assert_eq!(ledger.peak, 11);
}
