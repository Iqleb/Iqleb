use std::path::Path;

use iqleb_core::archive::{
    open_reader_with, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveReport,
    ArchiveRequest, ReadError,
};
use iqleb_core::ConversionCancellation;

use super::codecs::{Codec, CODECS, TAR_CODECS};
use super::raw::{Member, RawZip};
use super::support::{gzip, level, Tar};

const MIB: usize = 1 << 20;

struct Source {
    ext: &'static str,
    format: ArchiveFormat,
    bytes: Vec<u8>,
}

fn source(ext: &'static str, format: ArchiveFormat, bytes: Vec<u8>) -> Source {
    Source { ext, format, bytes }
}

fn sources(files: &[(&str, &[u8])]) -> Vec<Source> {
    let mut tar = Tar::default();
    for (name, body) in files {
        tar.file(name, body);
    }
    let tar = tar.finish();
    let zip = RawZip::with(
        files
            .iter()
            .map(|(name, body)| Member::stored(name.as_bytes(), body))
            .collect(),
    )
    .build();
    let mut found = vec![source("zip", ArchiveFormat::Zip, zip)];
    found.extend(tar_sources(&tar));
    found
}

fn tar_sources(tar: &[u8]) -> Vec<Source> {
    let mut found = vec![
        source("tar", ArchiveFormat::Tar, tar.to_vec()),
        source("tgz", ArchiveFormat::TarGz, gzip(tar)),
    ];
    found.extend(compressed_tar_sources(tar));
    found
}

fn streams(body: &[u8]) -> Vec<Source> {
    CODECS
        .iter()
        .map(|codec| source(codec.extension(), codec.single(), codec.encode(body)))
        .collect()
}

fn open_failure(error: ReadError) -> String {
    match error {
        ReadError::Refused(refusal) => refusal.kind().to_string(),
        other => other.to_string(),
    }
}

fn run(
    dir: &Path,
    source: &Source,
    limits: &ArchiveLimits,
    options: &ArchiveOptions,
) -> Result<ArchiveReport, String> {
    let input = dir.join(format!("input.{}", source.ext));
    std::fs::write(&input, &source.bytes).unwrap();
    let output = dir.join("output.bin");
    let cancellation = ConversionCancellation::new();
    let mut reader =
        open_reader_with(source.format, &input, limits, &cancellation).map_err(open_failure)?;
    let target = if source.format == ArchiveFormat::Tar {
        ArchiveFormat::TarGz
    } else {
        ArchiveFormat::Tar
    };
    let options = ArchiveOptions {
        level: (target != ArchiveFormat::Tar).then_some(1),
        ..*options
    };
    repack(
        &ArchiveRequest::new(&input, &output, &options, limits, &cancellation),
        &mut reader,
        &mut writer(target).unwrap(),
        |_| {},
    )
    .map_err(|error| error.kind().to_string())
}

fn each(
    sources: Vec<Source>,
    limits: &ArchiveLimits,
    options: &ArchiveOptions,
) -> Vec<(&'static str, Result<ArchiveReport, String>)> {
    sources
        .into_iter()
        .map(|source| {
            let dir = tempfile::tempdir().unwrap();
            (source.ext, run(dir.path(), &source, limits, options))
        })
        .collect()
}

fn each_format(
    files: &[(&str, &[u8])],
    limits: &ArchiveLimits,
    options: &ArchiveOptions,
) -> Vec<(&'static str, Result<ArchiveReport, String>)> {
    each(sources(files), limits, options)
}

fn each_stream(
    body: &[u8],
    limits: &ArchiveLimits,
    options: &ArchiveOptions,
) -> Vec<(&'static str, Result<ArchiveReport, String>)> {
    each(streams(body), limits, options)
}

fn options() -> ArchiveOptions {
    level(1)
}

#[test]
fn the_entry_count_limit_holds_at_the_limit_and_refuses_above_it() {
    let files: [(&str, &[u8]); 5] = [
        ("a", b"1"),
        ("b", b"2"),
        ("c", b"3"),
        ("d", b"4"),
        ("e", b"5"),
    ];
    for (max_entries, expect) in [(5, None), (4, Some("archive-entry-limit"))] {
        let limits = ArchiveLimits {
            max_entries,
            ..ArchiveLimits::default()
        };
        for (ext, result) in each_format(&files, &limits, &options()) {
            assert_eq!(result.err().as_deref(), expect, "{ext} at {max_entries}");
        }
    }
}

#[test]
fn the_total_size_limit_holds_at_the_limit_and_refuses_above_it() {
    let files: [(&str, &[u8]); 3] = [("a", &[1; 1000]), ("b", &[2; 1000]), ("c", &[3; 1000])];
    for (max_total_bytes, expect) in [(3000, None), (2999, Some("archive-total-limit"))] {
        let limits = ArchiveLimits {
            max_total_bytes,
            ..ArchiveLimits::default()
        };
        for (ext, result) in each_format(&files, &limits, &options()) {
            assert_eq!(
                result.err().as_deref(),
                expect,
                "{ext} at {max_total_bytes}"
            );
        }
    }
}

fn padded_tar(filler: usize) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.pax(&[("comment", &vec![b'x'; filler])]);
    tar.file("a", &[1; 1000]).file("b", &[2; 1000]);
    tar.finish()
}

fn compressed_tar_sources(tar: &[u8]) -> Vec<Source> {
    TAR_CODECS
        .iter()
        .map(|codec| {
            source(
                codec.tar_extension().unwrap(),
                codec.tarred().unwrap(),
                codec.encode(tar),
            )
        })
        .collect()
}

#[test]
fn the_decoded_stream_of_a_compressed_tar_is_bounded_by_the_limit_plus_its_framing_allowance() {
    let tar = padded_tar(256 * 1024);
    let max_entries = 2;
    let allowance = max_entries * 1024 + 11 * 1024;
    let stream = tar.len() as u64;
    for (max_total_bytes, refused) in [
        (stream - allowance, false),
        (stream - allowance - 1025, true),
    ] {
        let limits = ArchiveLimits {
            max_entries,
            max_total_bytes,
            ..ArchiveLimits::default()
        };
        for (ext, result) in each(compressed_tar_sources(&tar), &limits, &options()) {
            let kind = result.err();
            let held = match kind.as_deref() {
                None => !refused,
                Some(kind) => refused && kind == "archive-total-limit",
            };
            assert!(held, "{ext} at {max_total_bytes}: {kind:?}");
        }
    }
}

#[test]
fn a_compressed_tar_whose_entries_stay_small_but_whose_stream_grows_is_refused() {
    let tar = padded_tar(512 * 1024);
    let limits = ArchiveLimits {
        max_entries: 2,
        max_total_bytes: 2000,
        ..ArchiveLimits::default()
    };
    for (ext, result) in each(compressed_tar_sources(&tar), &limits, &options()) {
        assert_eq!(
            result.err().as_deref(),
            Some("archive-total-limit"),
            "{ext}"
        );
    }
}

#[test]
fn a_compressed_tar_converts_when_the_stream_guard_arithmetic_would_overflow() {
    let tar = padded_tar(256 * 1024);
    for (max_entries, max_total_bytes) in [
        (1 << 54, 3000),
        (u64::MAX, 3000),
        (2, u64::MAX - 5000),
        (u64::MAX, u64::MAX),
    ] {
        let limits = ArchiveLimits {
            max_entries,
            max_total_bytes,
            ..ArchiveLimits::default()
        };
        for (ext, result) in each(compressed_tar_sources(&tar), &limits, &options()) {
            assert_eq!(
                result.err(),
                None,
                "{ext} at {max_entries} entries and {max_total_bytes} bytes"
            );
        }
    }
}

#[test]
fn the_total_size_limit_holds_at_the_limit_and_refuses_above_it_for_a_single_file_stream() {
    for (max_total_bytes, expect) in [(3000, None), (2999, Some("archive-total-limit"))] {
        let limits = ArchiveLimits {
            max_total_bytes,
            ..ArchiveLimits::default()
        };
        for (ext, result) in each_stream(&[1; 3000], &limits, &options()) {
            assert_eq!(
                result.err().as_deref(),
                expect,
                "{ext} at {max_total_bytes}"
            );
        }
    }
}

#[test]
fn the_entry_size_limit_holds_at_the_limit_and_refuses_above_it() {
    let files: [(&str, &[u8]); 1] = [("a", &[1; 1000])];
    for (max_entry_bytes, expect) in [(1000, None), (999, Some("archive-entry-ratio"))] {
        let limits = ArchiveLimits {
            max_entry_bytes,
            ..ArchiveLimits::default()
        };
        let all = each_format(&files, &limits, &options())
            .into_iter()
            .chain(each_stream(&[1; 1000], &limits, &options()));
        for (ext, result) in all {
            assert_eq!(
                result.err().as_deref(),
                expect,
                "{ext} at {max_entry_bytes}"
            );
        }
    }
}

#[test]
fn the_name_length_limit_holds_at_the_limit_and_refuses_above_it() {
    let name = "n".repeat(50);
    let files: [(&str, &[u8]); 1] = [(&name, b"x")];
    for (max_name_bytes, expect) in [(50, None), (49, Some("archive-name-length"))] {
        let limits = ArchiveLimits {
            max_name_bytes,
            ..ArchiveLimits::default()
        };
        for (ext, result) in each_format(&files, &limits, &options()) {
            assert_eq!(result.err().as_deref(), expect, "{ext} at {max_name_bytes}");
        }
    }
}

#[test]
fn the_hard_link_ceiling_holds_at_the_limit_and_refuses_above_it() {
    let mut tar = Tar::default();
    tar.file("file", &[9; 2000]).entry("link", b'1', "file");
    let tar = tar.finish();
    for (max_hardlink_bytes, expect) in [(2000, None), (1999, Some("archive-hardlink-limit"))] {
        let limits = ArchiveLimits {
            max_hardlink_bytes,
            ..ArchiveLimits::default()
        };
        for (ext, result) in each(tar_sources(&tar), &limits, &options()) {
            assert_eq!(
                result.err().as_deref(),
                expect,
                "{ext} at {max_hardlink_bytes}"
            );
        }
    }
}

#[test]
fn the_memory_budget_refuses_each_format_before_any_body() {
    let files: [(&str, &[u8]); 1] = [("a", &[1; 1000])];
    let limits = ArchiveLimits {
        memory_bytes: Some(1024),
        ..ArchiveLimits::default()
    };
    let all = each_format(&files, &limits, &options())
        .into_iter()
        .chain(each_stream(&[1; 1000], &limits, &options()));
    for (ext, result) in all {
        assert_eq!(
            result.err().as_deref(),
            Some("archive-needs-memory"),
            "{ext}"
        );
    }
}

#[test]
fn a_real_deflate_bomb_is_refused_before_its_body_is_expanded() {
    let member = Member {
        crc: 0,
        ..Member::deflated(b"zeros", &vec![0; 80 * MIB])
    };
    assert!(
        member.body.len() * 500 < 80 * MIB,
        "the fixture must exceed its ceiling"
    );
    let dir = tempfile::tempdir().unwrap();
    let result = run(
        dir.path(),
        &source(
            "zip",
            ArchiveFormat::Zip,
            RawZip::with(vec![member]).build(),
        ),
        &ArchiveLimits::default(),
        &options(),
    );
    assert_eq!(result.err().as_deref(), Some("archive-entry-ratio"));
    assert!(!dir.path().join("output.bin").exists());
}

#[test]
fn a_deflate_body_longer_than_its_header_says_is_refused_as_damaged_while_copying() {
    let member = Member {
        size: MIB as u32,
        crc: 0,
        ..Member::deflated(b"lies", &vec![7; 3 * MIB])
    };
    let dir = tempfile::tempdir().unwrap();
    let result = run(
        dir.path(),
        &source(
            "zip",
            ArchiveFormat::Zip,
            RawZip::with(vec![member]).build(),
        ),
        &ArchiveLimits::default(),
        &options(),
    );
    assert_eq!(result.err().as_deref(), Some("archive-size-mismatch"));
    assert!(!dir.path().join("output.bin").exists());
}

#[test]
fn a_decoder_charge_equal_to_the_memory_budget_opens_and_one_byte_less_refuses() {
    const FIXED: usize = 256 * 1024;
    for (codec, declared) in [(Codec::Bzip2, 4 * MIB), (Codec::Lz4, 8 * MIB)] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("input.{}", codec.extension()));
        std::fs::write(&input, codec.encode(&[1; 1000])).unwrap();
        for (memory, refused) in [(declared + FIXED, false), (declared + FIXED - 1, true)] {
            let limits = ArchiveLimits {
                memory_bytes: Some(memory),
                ..ArchiveLimits::default()
            };
            let result = open_reader_with(
                codec.single(),
                &input,
                &limits,
                &ConversionCancellation::new(),
            );
            assert_eq!(
                matches!(result, Err(ReadError::Refused(_))),
                refused,
                "{codec:?} at {memory}"
            );
        }
    }
}
