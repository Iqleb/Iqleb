use std::io;
use std::path::Path;

use iqleb_core::archive::{
    inspect_archive, open_reader, open_reader_with, repack, writer, AnyReader, AnyWriter,
    ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveRequest, ContainerInfo, Entry,
    EntryReader, EntryWriter, OutputSink, ReadError, WriterCaps,
};
use iqleb_core::ConversionCancellation;

use super::codecs::{archive_level, Codec, CODECS, TAR_CODECS};
use super::support::{sample_zip, Tar};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    ReaderEntry,
    ReaderBody,
    Begin,
    StartEntry,
    WriteBody,
    FinishEntry,
    Finish,
}

const STAGES: [Stage; 7] = [
    Stage::ReaderEntry,
    Stage::ReaderBody,
    Stage::Begin,
    Stage::StartEntry,
    Stage::WriteBody,
    Stage::FinishEntry,
    Stage::Finish,
];

struct TripReader {
    inner: AnyReader,
    stage: Stage,
    cancellation: ConversionCancellation,
}

impl EntryReader for TripReader {
    fn container(&self) -> &ContainerInfo {
        self.inner.container()
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        if self.stage == Stage::ReaderEntry {
            self.cancellation.cancel();
        }
        self.inner.next_entry()
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        if self.stage == Stage::ReaderBody {
            self.cancellation.cancel();
        }
        self.inner.read_body(buf)
    }

    fn working_set_bytes(&self) -> usize {
        self.inner.working_set_bytes()
    }
}

struct TripWriter {
    inner: AnyWriter,
    stage: Stage,
    cancellation: ConversionCancellation,
}

impl TripWriter {
    fn trip(&self, at: Stage) {
        if self.stage == at {
            self.cancellation.cancel();
        }
    }
}

impl EntryWriter for TripWriter {
    fn caps(&self) -> &WriterCaps {
        self.inner.caps()
    }

    fn begin(&mut self, sink: &mut dyn OutputSink, level: Option<u32>) -> io::Result<()> {
        self.trip(Stage::Begin);
        self.inner.begin(sink, level)
    }

    fn start_entry(&mut self, sink: &mut dyn OutputSink, entry: &Entry) -> io::Result<()> {
        self.trip(Stage::StartEntry);
        self.inner.start_entry(sink, entry)
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        self.trip(Stage::WriteBody);
        self.inner.write_body(sink, bytes)
    }

    fn finish_entry(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        self.trip(Stage::FinishEntry);
        self.inner.finish_entry(sink)
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        self.trip(Stage::Finish);
        self.inner.finish(sink)
    }

    fn working_set_bytes(&self) -> usize {
        self.inner.working_set_bytes()
    }
}

fn directory_names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

struct Fixture {
    name: String,
    format: ArchiveFormat,
    bytes: Vec<u8>,
}

fn sample_tar() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.entry("docs/", b'5', "")
        .file("docs/readme.txt", &b"hello archive\n".repeat(500))
        .file("stored.bin", &(0..=255).collect::<Vec<u8>>())
        .file("empty", b"")
        .entry("link", b'2', "docs/readme.txt");
    tar.finish()
}

fn zip_fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.zip");
    sample_zip(&path);
    Fixture {
        name: "in.zip".to_string(),
        format: ArchiveFormat::Zip,
        bytes: std::fs::read(path).unwrap(),
    }
}

fn tar_fixture(codec: Codec) -> Fixture {
    Fixture {
        name: format!("in.{}", codec.tar_extension().unwrap()),
        format: codec.tarred().unwrap(),
        bytes: codec.encode(&sample_tar()),
    }
}

fn stream_fixture(codec: Codec) -> Fixture {
    Fixture {
        name: format!("in.{}", codec.extension()),
        format: codec.single(),
        bytes: codec.encode(&b"hello archive\n".repeat(500)),
    }
}

const MULTI_TARGETS: [ArchiveFormat; 6] = [
    ArchiveFormat::Zip,
    ArchiveFormat::Tar,
    ArchiveFormat::TarGz,
    ArchiveFormat::TarZst,
    ArchiveFormat::TarXz,
    ArchiveFormat::TarBz2,
];

const STREAM_TARGETS: [ArchiveFormat; 6] = [
    ArchiveFormat::Zip,
    ArchiveFormat::Tar,
    ArchiveFormat::Zstd,
    ArchiveFormat::Xz,
    ArchiveFormat::Bzip2,
    ArchiveFormat::Lz4,
];

fn routes() -> Vec<(Fixture, ArchiveFormat)> {
    let mut found: Vec<(Fixture, ArchiveFormat)> = MULTI_TARGETS
        .iter()
        .map(|target| (zip_fixture(), *target))
        .collect();
    for codec in TAR_CODECS {
        for target in [
            ArchiveFormat::Zip,
            ArchiveFormat::Tar,
            ArchiveFormat::TarZst,
        ] {
            found.push((tar_fixture(codec), target));
        }
    }
    for codec in CODECS {
        for target in STREAM_TARGETS {
            if target != codec.single() {
                found.push((stream_fixture(codec), target));
            }
        }
    }
    found
}

fn fixtures() -> Vec<Fixture> {
    let mut found = vec![zip_fixture()];
    found.extend(TAR_CODECS.map(tar_fixture));
    found.extend(CODECS.map(stream_fixture));
    found
}

fn cancelled_at(
    stage: Stage,
    fixture: &Fixture,
    target: ArchiveFormat,
    preexisting: bool,
) -> (String, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(&fixture.name);
    std::fs::write(&input, &fixture.bytes).unwrap();
    let output = dir.path().join("out.bin");
    if preexisting {
        std::fs::write(&output, b"previous").unwrap();
    }
    let cancellation = ConversionCancellation::new();
    let mut reader = TripReader {
        inner: open_reader(fixture.format, &input).unwrap(),
        stage,
        cancellation: cancellation.clone(),
    };
    let mut target_writer = TripWriter {
        inner: writer(target).unwrap(),
        stage,
        cancellation: cancellation.clone(),
    };
    let options = ArchiveOptions {
        level: archive_level(target),
        fail_on_loss: false,
    };
    let limits = ArchiveLimits::default();
    let error = repack(
        &ArchiveRequest::new(&input, &output, &options, &limits, &cancellation),
        &mut reader,
        &mut target_writer,
        |_| {},
    )
    .unwrap_err();
    if preexisting {
        assert_eq!(std::fs::read(&output).unwrap(), b"previous", "{stage:?}");
    }
    (error.kind().to_string(), directory_names(dir.path()))
}

#[test]
fn cancelling_at_every_stage_publishes_nothing_and_leaves_no_staging_file() {
    for (fixture, target) in routes() {
        for stage in STAGES {
            let (kind, left) = cancelled_at(stage, &fixture, target, false);
            assert_eq!(
                kind, "cancelled",
                "{stage:?} from {} into {target:?}",
                fixture.name
            );
            assert_eq!(
                left,
                [fixture.name.as_str()],
                "{stage:?} from {} into {target:?}",
                fixture.name
            );
        }
    }
}

#[test]
fn cancelling_at_every_stage_leaves_an_existing_output_unchanged() {
    let mut cases: Vec<(Fixture, ArchiveFormat)> = [
        ArchiveFormat::TarGz,
        ArchiveFormat::TarZst,
        ArchiveFormat::TarXz,
        ArchiveFormat::TarBz2,
    ]
    .into_iter()
    .map(|target| (zip_fixture(), target))
    .collect();
    for codec in CODECS {
        let other = CODECS[(CODECS.iter().position(|own| *own == codec).unwrap() + 1) % 4];
        cases.push((stream_fixture(codec), other.single()));
    }
    for (fixture, target) in cases {
        for stage in STAGES {
            let (kind, left) = cancelled_at(stage, &fixture, target, true);
            assert_eq!(kind, "cancelled", "{stage:?} into {target:?}");
            let mut expected = vec![fixture.name.clone(), "out.bin".to_string()];
            expected.sort();
            assert_eq!(left, expected, "{stage:?} into {target:?}");
        }
    }
}

#[test]
fn cancelling_before_the_call_stops_before_any_entry_is_read() {
    for fixture in fixtures() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(&fixture.name);
        std::fs::write(&input, &fixture.bytes).unwrap();
        let output = dir.path().join("out.tar");
        let cancellation = ConversionCancellation::new();
        cancellation.cancel();
        let mut reader = open_reader(fixture.format, &input).unwrap();
        let options = ArchiveOptions::default();
        let limits = ArchiveLimits::default();
        let error = repack(
            &ArchiveRequest::new(&input, &output, &options, &limits, &cancellation),
            &mut reader,
            &mut writer(ArchiveFormat::Tar).unwrap(),
            |_| {},
        )
        .unwrap_err();
        assert_eq!(error.kind(), "cancelled", "{}", fixture.name);
        assert_eq!(
            directory_names(dir.path()),
            [fixture.name.as_str()],
            "{}",
            fixture.name
        );
    }
}

#[test]
fn inspection_stops_when_cancelled() {
    for fixture in fixtures() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(&fixture.name);
        std::fs::write(&input, &fixture.bytes).unwrap();
        let cancellation = ConversionCancellation::new();
        cancellation.cancel();
        let mut reader = open_reader(fixture.format, &input).unwrap();
        let error = inspect_archive(
            &input,
            &mut reader,
            &ArchiveLimits::default(),
            &cancellation,
        )
        .unwrap_err();
        assert_eq!(error.kind(), "cancelled", "{}", fixture.name);
    }
}

#[test]
fn opening_a_stream_stops_when_cancelled() {
    for codec in CODECS {
        let fixture = stream_fixture(codec);
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(&fixture.name);
        std::fs::write(&input, &fixture.bytes).unwrap();
        let cancellation = ConversionCancellation::new();
        cancellation.cancel();
        let result = open_reader_with(
            fixture.format,
            &input,
            &ArchiveLimits::default(),
            &cancellation,
        );
        assert!(
            matches!(result, Err(ReadError::Cancelled)),
            "{codec:?}: {:?}",
            result.err()
        );
    }
}
