use std::io::Write;
use std::path::{Path, PathBuf};

use super::{below_gate, decoded_past, probed, projected, refusal, window_closed};
use crate::cancel::ConversionCancellation;
use crate::format::{CsvOptions, InputFormat};
use crate::read::{open, SchemaScope};
use crate::test_support::Xorshift;

const CODECS: [&str; 5] = ["gz", "bz2", "xz", "zst", "lzma"];

fn encode(extension: &str, content: &[u8]) -> Vec<u8> {
    match extension {
        "gz" => {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(content).unwrap();
            encoder.finish().unwrap()
        }
        "bz2" => {
            let mut encoder =
                bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
            encoder.write_all(content).unwrap();
            encoder.finish().unwrap()
        }
        "xz" => {
            let mut encoder = liblzma::write::XzEncoder::new(Vec::new(), 6);
            encoder.write_all(content).unwrap();
            encoder.finish().unwrap()
        }
        "lzma" => {
            let options = liblzma::stream::LzmaOptions::new_preset(6).unwrap();
            let stream = liblzma::stream::Stream::new_lzma_encoder(&options).unwrap();
            let mut encoder = liblzma::write::XzEncoder::new_stream(Vec::new(), stream);
            encoder.write_all(content).unwrap();
            encoder.finish().unwrap()
        }
        _ => zstd::stream::encode_all(content, 0).unwrap(),
    }
}

fn write(dir: &Path, extension: &str, parts: &[&[u8]]) -> (PathBuf, u64) {
    let path = dir.join(format!("input.csv.{extension}"));
    let bytes: Vec<u8> = parts
        .iter()
        .flat_map(|part| encode(extension, part))
        .collect();
    std::fs::write(&path, &bytes).unwrap();
    (path, bytes.len() as u64)
}

fn text(len: usize) -> Vec<u8> {
    let mut content = b"id,name\n".to_vec();
    while content.len() < len {
        content.extend_from_slice(b"1,Amina\n");
    }
    content.truncate(len);
    content
}

#[test]
fn a_decoded_size_equal_to_the_limit_is_not_past_it_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    for extension in CODECS {
        let (path, len) = write(dir.path(), extension, &[&text(300_000)]);
        assert_eq!(decoded_past(&path, len, 300_000), None, "{extension}");
        assert_eq!(decoded_past(&path, len, 300_001), None, "{extension}");
    }
}

#[test]
fn a_decoded_size_one_byte_over_the_limit_is_past_it_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    for extension in CODECS {
        let (path, len) = write(dir.path(), extension, &[&text(300_000)]);
        assert_eq!(
            decoded_past(&path, len, 299_999),
            Some(300_000),
            "{extension}"
        );
    }
}

#[test]
fn a_later_member_or_frame_counts_toward_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    for extension in ["gz", "bz2", "xz", "zst"] {
        let (path, len) = write(dir.path(), extension, &[&text(200_000), &text(200_000)]);
        assert_eq!(decoded_past(&path, len, 400_000), None, "{extension}");
        assert!(decoded_past(&path, len, 399_999).is_some(), "{extension}");
    }
}

#[test]
fn a_ratio_below_the_projection_gate_is_left_to_the_main_pass() {
    let dir = tempfile::tempdir().unwrap();
    let mut noisy = Vec::new();
    let mut random = Xorshift(0x9E37_79B9_7F4A_7C15);
    while noisy.len() < 6 * 1024 * 1024 {
        noisy.extend_from_slice(format!("{:x},\n", random.next()).as_bytes());
    }
    let (path, len) = write(dir.path(), "gz", &[&noisy]);
    let limit = noisy.len() as u64 - 1;
    assert!(
        len * 4 > limit,
        "fixture must project under a quarter of the limit"
    );
    assert_eq!(decoded_past(&path, len, limit * 40), None);
    assert_eq!(decoded_past(&path, len, limit), Some(noisy.len() as u64));
}

#[test]
fn a_projection_at_the_gate_runs_the_full_pass() {
    let dir = tempfile::tempdir().unwrap();
    let content = text(8 * 1024 * 1024);
    for extension in ["gz", "zst"] {
        let (path, len) = write(dir.path(), extension, &[&content]);
        let at_gate = content.len() as u64 * 4;
        assert_eq!(decoded_past(&path, len, at_gate), None, "{extension}");
        assert_eq!(
            decoded_past(&path, len, content.len() as u64 - 1),
            Some(content.len() as u64),
            "{extension}"
        );
    }
}

#[test]
fn a_damaged_stream_is_left_to_the_main_pass() {
    let dir = tempfile::tempdir().unwrap();
    for extension in CODECS {
        let (path, len) = write(dir.path(), extension, &[&text(200_000)]);
        let mut bytes = std::fs::read(&path).unwrap();
        let middle = bytes.len() / 2;
        bytes.truncate(middle);
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(decoded_past(&path, len, 1_000_000), None, "{extension}");
    }
}

#[test]
fn a_plain_or_empty_file_is_never_past_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("input.csv");
    std::fs::write(&plain, text(1000)).unwrap();
    assert_eq!(decoded_past(&plain, 1000, 1), None);
    let empty = dir.path().join("empty.csv.gz");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(decoded_past(&empty, 0, 0), None);
}

const AHEAD: u64 = crate::read::guard::PROBE_READ_AHEAD_BYTES;

#[test]
fn the_projection_scales_the_window_to_the_whole_file() {
    assert_eq!(projected(8, 4, 2 + AHEAD), 16);
    assert_eq!(projected(10, 10, 0), 100);
    assert_eq!(projected(10, 10, AHEAD), 100);
    assert_eq!(projected(u64::MAX, u64::MAX, 1), u64::MAX);
}

#[test]
fn the_gate_skips_only_a_projection_under_a_quarter_of_the_limit() {
    let len = AHEAD + 4;
    let consumed = AHEAD + 2;
    let at_gate = 4 * (2 * AHEAD + 8);
    assert!(!below_gate(4, len, consumed, at_gate));
    assert!(below_gate(4, len, consumed, at_gate + 4));
    assert!(!below_gate(4, len, len, at_gate + 4));
    assert!(!below_gate(4, len, len + 1, at_gate + 4));
}

#[test]
fn the_window_closes_on_either_bound() {
    assert!(window_closed(crate::read::guard::PROBE_DECODED_BYTES, 0));
    assert!(window_closed(0, crate::read::guard::PROBE_COMPRESSED_BYTES));
    assert!(!window_closed(
        crate::read::guard::PROBE_DECODED_BYTES - 1,
        crate::read::guard::PROBE_COMPRESSED_BYTES - 1
    ));
}

fn noise(len: usize) -> Vec<u8> {
    let mut random = Xorshift(0x2545_F491_4F6C_DD1D);
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() < len {
        bytes.extend_from_slice(&random.next().to_le_bytes());
    }
    bytes.truncate(len);
    bytes
}

const MIB: usize = 1 << 20;

#[test]
fn a_dense_head_with_a_late_bomb_is_left_to_the_streaming_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut content = noise(2 * MIB);
    content.extend(vec![b'\n'; 12 * MIB]);
    let (path, len) = write(dir.path(), "gz", &[&content]);
    assert_eq!(decoded_past(&path, len, 12 * MIB as u64), None);
}

#[test]
fn a_window_that_projects_high_keeps_the_full_pass_through_a_dense_middle() {
    let dir = tempfile::tempdir().unwrap();
    let mut content = vec![b'\n'; 5 * MIB];
    content.extend(noise(2 * MIB));
    content.extend(vec![b'\n'; 150 * MIB]);
    let (path, len) = write(dir.path(), "gz", &[&content]);
    assert!(decoded_past(&path, len, 100 * MIB as u64).is_some());
}

#[test]
fn opening_a_stream_past_the_cap_is_refused_before_any_byte_is_read_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    let bomb = vec![b'a'; 64 * MIB + 1];
    for extension in CODECS {
        let (path, _) = write(dir.path(), extension, &[&bomb]);
        let error = complete_open(&path)
            .err()
            .unwrap_or_else(|| panic!("{extension} opened"));
        assert_eq!(error.kind(), "decompression-bomb", "{extension}");
    }
}

#[test]
fn opening_a_stream_at_the_cap_succeeds_for_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    let fits = vec![b'a'; 64 * MIB];
    for extension in CODECS {
        let (path, _) = write(dir.path(), extension, &[&fits]);
        assert!(complete_open(&path).is_ok(), "{extension}");
    }
}

fn complete_open(path: &Path) -> Result<crate::read::BatchSource, crate::IqlebError> {
    open_csv(path, SchemaScope::Complete(&mut |_| {}))
}

fn open_csv(
    path: &Path,
    scope: SchemaScope<'_>,
) -> Result<crate::read::BatchSource, crate::IqlebError> {
    open(
        path,
        InputFormat::Csv,
        None,
        &CsvOptions::default(),
        &[],
        scope,
        &ConversionCancellation::new(),
    )
}

#[test]
fn a_sampling_open_of_a_stream_past_the_cap_is_not_refused() {
    let dir = tempfile::tempdir().unwrap();
    let row = format!("1,{}\n", "A".repeat(4000)).into_bytes();
    let mut bomb = b"id,name\n".to_vec();
    while bomb.len() <= 64 * MIB {
        bomb.extend_from_slice(&row);
    }
    let (path, _) = write(dir.path(), "zst", &[&bomb]);
    assert!(open_csv(&path, SchemaScope::Sample).is_ok());
    assert!(complete_open(&path).is_err());
}

#[test]
fn the_refusal_names_the_limit_for_both_sizes() {
    let error = refusal(Path::new("big.csv.gz"), 64 * MIB as u64);
    assert_eq!(error.kind(), "decompression-bomb");
    let message = error.to_string();
    assert!(message.contains("expands to over 64.0 MiB"), "{message}");
    assert!(
        message.contains("above the 64.0 MiB safety limit"),
        "{message}"
    );
}

#[test]
fn only_the_streaming_text_formats_are_probed() {
    for format in [
        InputFormat::Csv,
        InputFormat::Tsv,
        InputFormat::Psv,
        InputFormat::Txt,
        InputFormat::Json,
        InputFormat::Jsonl,
    ] {
        assert!(probed(format), "{format:?}");
    }
    for format in [
        InputFormat::Parquet,
        InputFormat::Xlsx,
        InputFormat::Arrow,
        InputFormat::Avro,
        InputFormat::Orc,
        InputFormat::Sqlite,
        InputFormat::Pdf,
        InputFormat::Png,
    ] {
        assert!(!probed(format), "{format:?}");
    }
}
