use iqleb_core::archive::{open_reader_with, ArchiveFormat, ArchiveLimits, EntryReader, ReadError};
use iqleb_core::ConversionCancellation;

use super::codecs::{Codec, TAR_CODECS};
use super::corpus::entries_after_end_marker;
use super::support::{converted, failure_of, gzip, Failure, Tar};

fn archive() -> Vec<u8> {
    let mut tar = Tar::default();
    let body: Vec<u8> = (0..2_000_000_u32).map(|n| (n * 31 % 251) as u8).collect();
    tar.file("a.txt", b"first body").file("b/c.txt", &body);
    tar.finish()
}

fn gzip_form() -> (&'static str, ArchiveFormat, Vec<u8>) {
    ("tar.gz", ArchiveFormat::TarGz, gzip(&archive()))
}

fn filter_forms() -> Vec<(&'static str, ArchiveFormat, Vec<u8>)> {
    TAR_CODECS
        .iter()
        .map(|codec| {
            (
                codec.tar_extension().unwrap(),
                codec.tarred().unwrap(),
                codec.encode(&archive()),
            )
        })
        .collect()
}

fn forms() -> Vec<(&'static str, ArchiveFormat, Vec<u8>)> {
    let mut forms = vec![gzip_form()];
    forms.extend(filter_forms());
    forms
}

fn refused(extension: &str, bytes: &[u8]) -> Failure {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("input.{extension}"));
    let output = dir.path().join("output.tar");
    std::fs::write(&input, bytes).unwrap();
    let failure = failure_of(&input, &output, ArchiveFormat::Tar);
    assert!(!failure.message.is_empty(), "{extension}");
    assert!(!output.exists(), "{extension}");
    failure
}

#[test]
fn an_intact_stream_converts() {
    for (extension, _, bytes) in forms() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("input.{extension}"));
        let output = dir.path().join("output.tar");
        std::fs::write(&input, &bytes).unwrap();
        converted(&input, &output, ArchiveFormat::Tar);
        assert!(output.exists(), "{extension}");
    }
}

#[test]
fn a_stream_missing_its_last_byte_is_damaged() {
    for (extension, _, mut bytes) in forms() {
        bytes.pop();
        refused(extension, &bytes);
    }
}

#[test]
fn bytes_after_the_stream_are_damaged() {
    for (extension, _, mut bytes) in forms() {
        bytes.extend_from_slice(b"trailing bytes that are no stream");
        refused(extension, &bytes);
    }
}

#[test]
fn a_failed_gzip_trailer_is_damaged() {
    for offset in [8, 4] {
        let (extension, _, mut bytes) = gzip_form();
        let at = bytes.len() - offset;
        bytes[at] ^= 1;
        refused(extension, &bytes);
    }
}

#[test]
fn a_failed_stream_checksum_after_the_end_marker_is_damaged() {
    for codec in TAR_CODECS {
        let mut bytes = codec.encode(&archive());
        let back = match codec {
            Codec::Zstd => 1,
            Codec::Xz => 10,
            _ => 2,
        };
        let at = bytes.len() - back;
        bytes[at] ^= 1;
        refused(codec.tar_extension().unwrap(), &bytes);
    }
}

#[test]
fn cancelling_before_the_drain_stops_it() {
    for (extension, format, bytes) in forms() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("input.{extension}"));
        std::fs::write(&input, &bytes).unwrap();
        let cancellation = ConversionCancellation::new();
        let mut reader =
            open_reader_with(format, &input, &ArchiveLimits::default(), &cancellation).unwrap();
        for _ in 0..2 {
            assert!(reader.next_entry().unwrap().is_some(), "{extension}");
        }
        cancellation.cancel();
        assert!(
            matches!(reader.next_entry(), Err(ReadError::Cancelled)),
            "{extension}"
        );
    }
}

#[test]
fn a_tail_beyond_the_expansion_ceiling_is_refused() {
    let mut tar = archive();
    tar.extend(std::iter::repeat_n(0_u8, 80 << 20));
    let mut forms = vec![("tar.gz", gzip(&tar))];
    forms.extend(
        TAR_CODECS
            .iter()
            .map(|codec| (codec.tar_extension().unwrap(), codec.encode(&tar))),
    );
    for (extension, bytes) in forms {
        let failure = refused(extension, &bytes);
        assert_eq!(
            failure.kind, "archive-total-limit",
            "{extension}: {}",
            failure.message
        );
    }
}

fn drained_tail(extra: usize) -> Result<(), ReadError> {
    let mut tar = archive();
    tar.extend(std::iter::repeat_n(0_u8, extra));
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.tar.gz");
    std::fs::write(&input, gzip(&tar)).unwrap();
    let mut reader = open_reader_with(
        ArchiveFormat::TarGz,
        &input,
        &ArchiveLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    while reader.next_entry()?.is_some() {}
    Ok(())
}

#[test]
fn a_tail_of_exactly_the_expansion_ceiling_is_read() {
    let ceiling = 64 << 20;
    let room = ceiling - archive().len();
    drained_tail(room).unwrap();
    assert!(matches!(drained_tail(room + 1), Err(ReadError::Refused(_))));
}

#[test]
fn a_plain_tar_stays_at_its_end_marker() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.tar");
    std::fs::write(&input, entries_after_end_marker()).unwrap();
    let mut reader = open_reader_with(
        ArchiveFormat::Tar,
        &input,
        &ArchiveLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    assert!(reader.next_entry().unwrap().is_some());
    for _ in 0..4 {
        assert!(reader.next_entry().unwrap().is_none());
    }
}
