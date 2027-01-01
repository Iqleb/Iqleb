#![cfg(target_os = "linux")]

use super::avro_bounds_memory::in_capped_child;
use super::avro_support::{append_avro_long, write_raw_ocf_with_codec};
use std::io::Write;
use std::path::Path;

const SYNC: [u8; 16] = [0xa5; 16];
const SCHEMA: &str = r#"{"type":"record","name":"R","fields":[{"name":"a","type":"long"}]}"#;
const BUDGET_LOG: u8 = 16;
const MODULE: &str = "avro_empty_block_bounds";
const TIGHT: u64 = 40 * 1024 * 1024;
const WIDE: u64 = 256 * 1024 * 1024;
const BUDGET: usize = 64 * 1024 * 1024;

fn append_block(path: &Path, count: u64, payload: &[u8]) {
    let mut block = Vec::new();
    append_avro_long(&mut block, count);
    append_avro_long(&mut block, payload.len() as u64);
    block.extend(payload);
    block.extend(SYNC);
    let mut bytes = std::fs::read(path).unwrap();
    bytes.extend(block);
    std::fs::write(path, bytes).unwrap();
}

fn zstd_declaring_window(exponent_byte: u8) -> Vec<u8> {
    vec![
        0x28,
        0xb5,
        0x2f,
        0xfd,
        0x00,
        exponent_byte,
        0x01,
        0x00,
        0x00,
    ]
}

fn one_row(codec: &str) -> Vec<u8> {
    let data = [10u8];
    match codec {
        "deflate" => {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&data).unwrap();
            encoder.finish().unwrap()
        }
        "zstandard" => zstd::encode_all(&data[..], 0).unwrap(),
        _ => data.to_vec(),
    }
}

fn file_with(path: &Path, codec: &str, empty_payload: &[u8]) {
    write_raw_ocf_with_codec(path, codec, SCHEMA, 0, &[]);
    append_block(path, 0, empty_payload);
    append_block(path, 1, &one_row(codec));
}

fn child(test: &str, headroom: u64, write: impl Fn(&Path), check: impl Fn(&Path)) {
    in_capped_child(&format!("{MODULE}::{test}"), headroom, write, check);
}

fn converts(path: &Path) {
    let info = iqleb_core::inspect(path, None).unwrap();
    assert_eq!(info.sample[0][0].as_deref(), Some("5"));
}

fn needs_memory(expected: &'static str) -> impl Fn(&Path) {
    move |path| {
        let error = iqleb_core::inspect(path, None).unwrap_err();
        assert_eq!(error.kind(), "needs-memory", "{error}");
        assert!(error.to_string().contains(expected), "{error}");
    }
}

fn zero_record_refusal(path: &Path) {
    let error = iqleb_core::inspect(path, None).unwrap_err();
    assert!(error.to_string().contains("zero-record block"), "{error}");
}

#[test]
fn an_empty_zstandard_block_over_the_block_budget_needs_memory() {
    child(
        "an_empty_zstandard_block_over_the_block_budget_needs_memory",
        TIGHT,
        |path| file_with(path, "zstandard", &zstd_declaring_window(17 << 3)),
        needs_memory("requires 128 MiB; limit is 64 MiB"),
    );
}

#[test]
fn an_empty_zstandard_block_just_over_the_block_budget_needs_memory() {
    child(
        "an_empty_zstandard_block_just_over_the_block_budget_needs_memory",
        TIGHT,
        |path| {
            file_with(
                path,
                "zstandard",
                &zstd_declaring_window(BUDGET_LOG << 3 | 1),
            )
        },
        needs_memory("requires 72 MiB; limit is 64 MiB"),
    );
}

#[test]
fn an_empty_zstandard_block_at_the_extreme_needs_memory() {
    child(
        "an_empty_zstandard_block_at_the_extreme_needs_memory",
        TIGHT,
        |path| file_with(path, "zstandard", &zstd_declaring_window(31 << 3 | 7)),
        needs_memory("limit is 64 MiB"),
    );
}

#[test]
fn an_empty_zstandard_block_at_the_block_budget_converts() {
    child(
        "an_empty_zstandard_block_at_the_block_budget_converts",
        WIDE,
        |path| file_with(path, "zstandard", &zstd_declaring_window(BUDGET_LOG << 3)),
        converts,
    );
}

#[test]
fn an_empty_zstandard_block_under_the_block_budget_converts_in_a_tight_cap() {
    child(
        "an_empty_zstandard_block_under_the_block_budget_converts_in_a_tight_cap",
        TIGHT,
        |path| file_with(path, "zstandard", &zstd_declaring_window(0)),
        converts,
    );
}

#[test]
fn an_empty_zstandard_block_from_the_encoder_converts_in_a_tight_cap() {
    child(
        "an_empty_zstandard_block_from_the_encoder_converts_in_a_tight_cap",
        TIGHT,
        |path| file_with(path, "zstandard", &zstd::encode_all(&[][..], 0).unwrap()),
        converts,
    );
}

#[test]
fn a_later_zstandard_frame_over_the_block_budget_needs_memory() {
    child(
        "a_later_zstandard_frame_over_the_block_budget_needs_memory",
        TIGHT,
        |path| {
            let mut payload = zstd_declaring_window(0);
            payload.extend(zstd_declaring_window(17 << 3));
            file_with(path, "zstandard", &payload);
        },
        needs_memory("requires 128 MiB; limit is 64 MiB"),
    );
}

#[test]
fn a_zstandard_block_with_content_is_refused_as_non_empty() {
    child(
        "a_zstandard_block_with_content_is_refused_as_non_empty",
        TIGHT,
        |path| {
            let mut payload = zstd_declaring_window(17 << 3);
            payload[4] = 0x80;
            payload.splice(6..6, [1, 0, 0, 0]);
            file_with(path, "zstandard", &payload);
        },
        zero_record_refusal,
    );
}

#[test]
fn an_empty_deflate_block_that_expands_is_refused_within_a_tight_cap() {
    child(
        "an_empty_deflate_block_that_expands_is_refused_within_a_tight_cap",
        TIGHT,
        |path| {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            let zeros = vec![0u8; 1 << 20];
            for _ in 0..128 {
                encoder.write_all(&zeros).unwrap();
            }
            file_with(path, "deflate", &encoder.finish().unwrap());
        },
        zero_record_refusal,
    );
}

#[test]
fn an_empty_deflate_block_converts_in_a_tight_cap() {
    child(
        "an_empty_deflate_block_converts_in_a_tight_cap",
        TIGHT,
        |path| {
            let encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            file_with(path, "deflate", &encoder.finish().unwrap());
        },
        converts,
    );
}

#[test]
fn an_empty_null_block_over_the_block_budget_is_refused_unread() {
    child(
        "an_empty_null_block_over_the_block_budget_is_refused_unread",
        TIGHT,
        |path| {
            write_raw_ocf_with_codec(path, "null", SCHEMA, 0, &[]);
            let mut block = Vec::new();
            append_avro_long(&mut block, 0);
            append_avro_long(&mut block, BUDGET as u64 + 1);
            let mut bytes = std::fs::read(path).unwrap();
            bytes.extend(block);
            std::fs::write(path, bytes).unwrap();
        },
        |path| {
            let error = iqleb_core::inspect(path, None).unwrap_err();
            assert!(error.to_string().contains("safety limit"), "{error}");
        },
    );
}

#[test]
fn an_empty_null_block_at_the_block_budget_is_read_then_refused_as_non_empty() {
    child(
        "an_empty_null_block_at_the_block_budget_is_read_then_refused_as_non_empty",
        WIDE,
        |path| {
            write_raw_ocf_with_codec(path, "null", SCHEMA, 0, &[]);
            append_block(path, 0, &vec![0u8; BUDGET]);
        },
        |path| {
            let error = iqleb_core::inspect(path, None).unwrap_err();
            assert!(error.to_string().contains("non-empty payload"), "{error}");
        },
    );
}

#[test]
fn an_empty_snappy_block_converts_in_a_tight_cap() {
    child(
        "an_empty_snappy_block_converts_in_a_tight_cap",
        TIGHT,
        |path| {
            write_raw_ocf_with_codec(path, "snappy", SCHEMA, 0, &[]);
            append_block(path, 0, &[0, 0, 0, 0, 0]);
            let mut row = snap::raw::Encoder::new().compress_vec(&[10]).unwrap();
            let mut crc = flate2::Crc::new();
            crc.update(&[10]);
            row.extend(crc.sum().to_be_bytes());
            append_block(path, 1, &row);
        },
        converts,
    );
}

#[test]
fn every_codec_reads_its_row_after_an_empty_block() {
    for codec in ["null", "deflate", "zstandard"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows.avro");
        let empty: Vec<u8> = match codec {
            "deflate" => {
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default())
                    .finish()
                    .unwrap()
            }
            "zstandard" => zstd::encode_all(&[][..], 0).unwrap(),
            _ => Vec::new(),
        };
        file_with(&path, codec, &empty);
        converts(&path);
    }
}
