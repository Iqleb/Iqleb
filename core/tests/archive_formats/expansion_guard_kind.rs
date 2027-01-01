use std::path::Path;

use iqleb_core::archive::{
    open_reader_with, repack, writer, ArchiveError, ArchiveFormat, ArchiveLimits, ArchiveOptions,
    ArchiveRequest, ReadError,
};
use iqleb_core::{ConversionCancellation, IqlebError};

use super::codecs::TAR_CODECS;
use super::support::Tar;

const MIB: usize = 1 << 20;

struct Bomb {
    ext: &'static str,
    format: ArchiveFormat,
    bytes: Vec<u8>,
}

fn bombs(tar: &[u8]) -> Vec<Bomb> {
    TAR_CODECS
        .into_iter()
        .map(|codec| Bomb {
            ext: codec.tar_extension().unwrap(),
            format: codec.tarred().unwrap(),
            bytes: codec.encode(tar),
        })
        .collect()
}

fn copy_pass_tar() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file("a", &vec![0; 65 * MIB]);
    tar.finish()
}

fn first_read_tar() -> Vec<u8> {
    let mut tar = Tar::default();
    tar.pax(&[("comment", &vec![b'x'; 512 * 1024])]);
    tar.file("a", &[1; 1000]);
    tar.finish()
}

fn refusal_of(dir: &Path, bomb: &Bomb, limits: &ArchiveLimits) -> ArchiveError {
    let input = dir.join(format!("input.{}", bomb.ext));
    std::fs::write(&input, &bomb.bytes).unwrap();
    let cancellation = ConversionCancellation::new();
    let mut reader = match open_reader_with(bomb.format, &input, limits, &cancellation) {
        Ok(reader) => reader,
        Err(ReadError::Refused(refusal)) => return ArchiveError::Refused(refusal),
        Err(other) => panic!("{}: {other}", bomb.ext),
    };
    let options = ArchiveOptions::default();
    repack(
        &ArchiveRequest::new(
            &input,
            &dir.join("output.tar"),
            &options,
            limits,
            &cancellation,
        ),
        &mut reader,
        &mut writer(ArchiveFormat::Tar).unwrap(),
        |_| {},
    )
    .expect_err(bomb.ext)
}

fn field_names(error: ArchiveError) -> Vec<&'static str> {
    IqlebError::from(error)
        .fields()
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn small_limits() -> ArchiveLimits {
    ArchiveLimits {
        max_entries: 2,
        max_total_bytes: 2000,
        ..ArchiveLimits::default()
    }
}

#[test]
fn an_expansion_refusal_in_the_copy_pass_has_the_kind_of_one_in_the_first_read() {
    let first = first_read_tar();
    let copy = copy_pass_tar();
    let dir = tempfile::tempdir().unwrap();
    let early = bombs(&first);
    let late = bombs(&copy);
    for (early, late) in early.iter().zip(late.iter()) {
        let early_error = refusal_of(dir.path(), early, &small_limits());
        let late_error = refusal_of(dir.path(), late, &ArchiveLimits::default());
        assert_eq!(early_error.kind(), "archive-total-limit", "{}", early.ext);
        assert_eq!(late_error.kind(), "archive-total-limit", "{}", late.ext);
        assert_eq!(
            field_names(late_error),
            field_names(early_error),
            "{}",
            late.ext
        );
    }
}
