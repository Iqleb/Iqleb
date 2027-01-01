use std::path::Path;

use iqleb_core::archive::{open_reader_with, ArchiveFormat, ArchiveLimits, ReadError, Refusal};
use iqleb_core::{ConversionCancellation, IqlebError, OutputFormat};

use super::support::{names, refusal, run, source, staged, Codec, CODECS};

const MIB: usize = 1 << 20;

fn convert_to_zip(input: &Path) -> (Result<(), IqlebError>, bool) {
    let output = input.with_file_name("hostile.zip");
    let result = run(input, &output, OutputFormat::Zip).map(|_| ());
    (result, output.exists())
}

fn refused(input: &Path) -> IqlebError {
    let (result, wrote) = convert_to_zip(input);
    assert!(!wrote, "{}", input.display());
    result.expect_err(&input.display().to_string())
}

fn staged_edit(
    codec: Codec,
    fixture: &str,
    edit: impl FnOnce(&mut Vec<u8>),
) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let name = format!("{fixture}.{}", codec.extension());
    let input = dir.path().join(name);
    let mut bytes = std::fs::read(super::support::fixture(&codec.fixture())).unwrap();
    edit(&mut bytes);
    std::fs::write(&input, bytes).unwrap();
    (dir, input)
}

fn tar_entry(name: &str, size: u64) -> Vec<u8> {
    let mut block = [0_u8; 512];
    block[..name.len()].copy_from_slice(name.as_bytes());
    block[100..108].copy_from_slice(b"0000644\0");
    block[108..116].copy_from_slice(b"0001750\0");
    block[116..124].copy_from_slice(b"0001750\0");
    block[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    block[136..148].copy_from_slice(b"13727562000\0");
    block[156] = b'0';
    block[257..263].copy_from_slice(b"ustar\0");
    block[263..265].copy_from_slice(b"00");
    block[148..156].fill(b' ');
    let sum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    block.to_vec()
}

fn tar_of_zeros(bytes: usize) -> Vec<u8> {
    let mut tar = tar_entry("zeros.bin", bytes as u64);
    tar.resize(512 + bytes, 0);
    tar.resize(tar.len() + 1024, 0);
    tar
}

#[test]
fn a_stream_cut_short_refuses_and_writes_nothing() {
    for codec in CODECS {
        for keep in [4_usize, 40, 1000, 9000] {
            let (dir, input) = staged_edit(codec, "cut", |bytes| bytes.truncate(keep));
            let error = refused(&input);
            assert!(!error.to_string().is_empty(), "{codec:?} {keep}");
            assert_eq!(
                names(dir.path()),
                [input.file_name().unwrap().to_string_lossy()]
            );
        }
        let (_dir, input) = staged_edit(codec, "tail", |bytes| {
            let keep = bytes.len() - 3;
            bytes.truncate(keep);
        });
        refused(&input);
    }
}

#[test]
fn a_damaged_checksum_or_payload_refuses() {
    for codec in CODECS {
        let (_dir, input) = staged_edit(codec, "sum", |bytes| {
            let last = bytes.len() - 1;
            bytes[last] ^= 0xff;
        });
        refused(&input);
        let (_dir, input) = staged_edit(codec, "mid", |bytes| {
            let middle = bytes.len() / 2;
            bytes[middle] ^= 0x55;
        });
        refused(&input);
    }
}

#[test]
fn bytes_after_the_last_frame_or_stream_refuse() {
    for codec in CODECS {
        let (_dir, input) = staged_edit(codec, "trail", |bytes| bytes.extend(b"trailing garbage"));
        let error = refused(&input);
        assert!(!error.to_string().is_empty(), "{codec:?}");
    }
}

#[test]
fn a_bad_second_frame_refuses_the_whole_file() {
    for codec in CODECS {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("joined.{}", codec.extension());
        let input = dir.path().join(&name);
        let mut bytes = std::fs::read(super::support::fixture(codec.joined_fixture())).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        std::fs::write(&input, bytes).unwrap();
        refused(&input);
    }
}

#[test]
fn empty_and_unsigned_files_refuse_by_name_of_the_codec() {
    for codec in CODECS {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("empty.{}", codec.extension()));
        std::fs::write(&input, b"").unwrap();
        assert!(refused(&input).to_string().contains("empty"), "{codec:?}");
        std::fs::write(&input, b"this is plain text, not a compressed stream").unwrap();
        assert!(
            refused(&input).to_string().contains("signature"),
            "{codec:?}"
        );
    }
}

#[test]
fn a_compression_bomb_stops_at_the_expansion_ceiling() {
    for codec in [Codec::Zstd, Codec::Xz, Codec::Bzip2] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("bomb.{}", codec.extension()));
        std::fs::write(&input, codec.encode(&vec![0_u8; 96 * MIB])).unwrap();
        let (result, wrote) = convert_to_zip(&input);
        assert!(!wrote, "{codec:?}");
        assert_eq!(
            refusal(&result.unwrap_err()),
            "archive-entry-ratio",
            "{codec:?}"
        );
    }
}

#[test]
fn a_compressed_tar_bomb_stops_at_the_expansion_ceiling() {
    let tar = tar_of_zeros(96 * MIB);
    for (codec, extension) in [
        (Codec::Zstd, "tar.zst"),
        (Codec::Xz, "tar.xz"),
        (Codec::Bzip2, "tar.bz2"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("bomb.{extension}"));
        std::fs::write(&input, codec.encode(&tar)).unwrap();
        let (result, wrote) = convert_to_zip(&input);
        assert!(!wrote, "{extension}");
        assert_eq!(
            refusal(&result.unwrap_err()),
            "archive-total-limit",
            "{extension}"
        );
    }
}

fn limited(megabytes: usize) -> ArchiveLimits {
    ArchiveLimits {
        memory_bytes: Some(megabytes * MIB),
        ..ArchiveLimits::default()
    }
}

fn open(format: ArchiveFormat, path: &Path, limits: &ArchiveLimits) -> Result<(), ReadError> {
    open_reader_with(format, path, limits, &ConversionCancellation::new()).map(|_| ())
}

fn memory_refusal(result: Result<(), ReadError>) {
    match result {
        Err(ReadError::Refused(Refusal::Memory { bytes, budget, .. })) => {
            assert!(bytes > budget, "{bytes} {budget}")
        }
        other => panic!("expected a memory refusal, got {other:?}"),
    }
}

#[test]
fn a_declared_zstd_window_above_the_budget_refuses_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "long-window.zst", "long.zst");
    memory_refusal(open(ArchiveFormat::Zstd, &input, &limited(64)));
    open(ArchiveFormat::Zstd, &input, &limited(512)).unwrap();

    let mut hostile = vec![0x28, 0xB5, 0x2F, 0xFD, 0x00, 0xF8];
    hostile.extend([0; 16]);
    let path = dir.path().join("window-bomb.zst");
    std::fs::write(&path, &hostile).unwrap();
    memory_refusal(open(ArchiveFormat::Zstd, &path, &limited(256)));
    let (result, wrote) = convert_to_zip(&path);
    assert!(!wrote);
    result.unwrap_err();
}

#[test]
fn a_declared_xz_dictionary_above_the_budget_refuses_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = source("data.csv.xz");
    assert_eq!(bytes[12..17], [0x02, 0x00, 0x21, 0x01, 0x16]);
    bytes[16] = 0x24;
    let path = dir.path().join("dictionary-bomb.xz");
    std::fs::write(&path, &bytes).unwrap();
    memory_refusal(open(ArchiveFormat::Xz, &path, &limited(256)));
    bytes[16] = 0x28;
    std::fs::write(&path, &bytes).unwrap();
    memory_refusal(open(ArchiveFormat::Xz, &path, &limited(256)));
    let (result, wrote) = convert_to_zip(&path);
    assert!(!wrote);
    result.unwrap_err();
}

#[test]
fn a_stream_that_fits_the_budget_reads_and_one_that_does_not_is_charged_by_size() {
    let dir = tempfile::tempdir().unwrap();
    let xz = staged(dir.path(), "data.csv.xz", "data.csv.xz");
    open(ArchiveFormat::Xz, &xz, &limited(64)).unwrap();
    memory_refusal(open(ArchiveFormat::Xz, &xz, &limited(8)));
    let zst = staged(dir.path(), "data.csv.zst", "data.csv.zst");
    open(ArchiveFormat::Zstd, &zst, &limited(64)).unwrap();
}

#[test]
fn a_later_frame_with_a_bigger_window_than_the_budget_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = source("data.csv.zst");
    bytes.extend(source("long-window.zst"));
    let path = dir.path().join("grows.zst");
    std::fs::write(&path, &bytes).unwrap();
    let limits = limited(64);
    let result = open(ArchiveFormat::Zstd, &path, &limits);
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn a_frame_that_needs_a_dictionary_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "needs-dictionary.zst", "needs-dictionary.zst");
    refused(&input);

    let mut forged = vec![0x28, 0xB5, 0x2F, 0xFD, 0x01, 0x58, 0x2A];
    forged.extend([0x01, 0x00, 0x00, 0x00]);
    let path = dir.path().join("forged-id.zst");
    std::fs::write(&path, forged).unwrap();
    refused(&path);
}

#[test]
fn a_skippable_frame_claiming_more_bytes_than_exist_refuses() {
    for (codec, magic) in [(Codec::Zstd, 0x184D_2A50_u32), (Codec::Lz4, 0x184D_2A5F)] {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = Vec::new();
        bytes.extend(magic.to_le_bytes());
        bytes.extend(u32::MAX.to_le_bytes());
        bytes.extend(b"short");
        let path = dir.path().join(format!("skip.{}", codec.extension()));
        std::fs::write(&path, bytes).unwrap();
        refused(&path);
    }
}

#[test]
fn many_empty_frames_do_not_hang_or_expand() {
    for codec in CODECS {
        let dir = tempfile::tempdir().unwrap();
        let one = codec.encode(b"");
        let path = dir.path().join(format!("empties.{}", codec.extension()));
        std::fs::write(&path, one.repeat(2000)).unwrap();
        let (result, _) = convert_to_zip(&path);
        let _ = result;
    }
}
