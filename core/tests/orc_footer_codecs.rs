use crate::common;
use crate::common::options::options_for;
use crate::orc_support_files::{orc_of, split_tail, with_tail};

use arrow::array::{Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use common::{convert_to, inspect};
use iqleb_core::OutputFormat;
use orc_rust::proto::CompressionKind;
use prost::Message;
use std::path::Path;
use std::sync::Arc;

const METADATA_LIMIT: usize = 64 * 1024 * 1024;
pub const UNDECODABLE: &str = "the ORC reader could not decode this file; it is probably damaged";

#[derive(Clone, Copy, Debug)]
enum Codec {
    Lz4,
    Snappy,
}

impl Codec {
    fn kind(self) -> CompressionKind {
        match self {
            Codec::Lz4 => CompressionKind::Lz4,
            Codec::Snappy => CompressionKind::Snappy,
        }
    }

    fn compress(self, bytes: &[u8]) -> Vec<u8> {
        match self {
            Codec::Lz4 => lz4_flex::block::compress(bytes),
            Codec::Snappy => snap::raw::Encoder::new()
                .compress_vec(bytes)
                .expect("compress Snappy block"),
        }
    }

    fn block(self, bytes: &[u8]) -> Vec<u8> {
        framed(&self.compress(bytes))
    }
}

fn framed(compressed: &[u8]) -> Vec<u8> {
    let header = (compressed.len() as u32) << 1;
    let mut block = header.to_le_bytes()[..3].to_vec();
    block.extend_from_slice(compressed);
    block
}

pub fn plain_orc() -> Vec<u8> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("name", DataType::Utf8, true),
    ]));
    let ids = (0..500).collect::<Vec<i64>>();
    let names = ids
        .iter()
        .map(|id| Some(format!("row {}", id % 7)))
        .collect::<Vec<_>>();
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from(ids)) as _,
            Arc::new(StringArray::from(names)) as _,
        ],
    )
    .expect("valid ORC batch");
    orc_of(&batch)
}

fn recompress(bytes: &[u8], codec: Codec, stream_block: impl Fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
    let (footer_start, mut postscript, mut footer) = split_tail(bytes);
    let metadata_start = footer_start - postscript.metadata_length() as usize;
    let mut packed = bytes[..3].to_vec();
    for stripe in &mut footer.stripes {
        let offset = stripe.offset.unwrap() as usize;
        let index_length = stripe.index_length.unwrap() as usize;
        let stripe_footer_start = offset + index_length + stripe.data_length.unwrap() as usize;
        let mut stripe_footer = orc_rust::proto::StripeFooter::decode(
            &bytes
                [stripe_footer_start..stripe_footer_start + stripe.footer_length.unwrap() as usize],
        )
        .expect("decode stripe footer");
        let new_offset = packed.len();
        let mut raw = offset;
        let mut index_bytes = 0;
        for stream in &mut stripe_footer.streams {
            let length = stream.length.unwrap() as usize;
            let block = stream_block(&bytes[raw..raw + length]);
            if raw - offset < index_length {
                index_bytes += block.len();
            }
            stream.length = Some(block.len() as u64);
            packed.extend_from_slice(&block);
            raw += length;
        }
        let stripe_footer_block = codec.block(&stripe_footer.encode_to_vec());
        let streams_len = packed.len() - new_offset;
        packed.extend_from_slice(&stripe_footer_block);
        stripe.offset = Some(new_offset as u64);
        stripe.index_length = Some(index_bytes as u64);
        stripe.data_length = Some((streams_len - index_bytes) as u64);
        stripe.footer_length = Some(stripe_footer_block.len() as u64);
    }
    footer.content_length = Some(packed.len() as u64);
    postscript.compression = Some(codec.kind().into());
    postscript.compression_block_size = Some(256 * 1024);
    with_tail(
        packed,
        &codec.block(&bytes[metadata_start..footer_start]),
        &codec.block(&footer.encode_to_vec()),
        postscript,
    )
}

fn tail_only(footer: &[u8], codec: Codec) -> Vec<u8> {
    let postscript = orc_rust::proto::PostScript {
        footer_length: Some(footer.len() as u64),
        compression: Some(codec.kind().into()),
        compression_block_size: Some(256 * 1024),
        magic: Some("ORC".to_string()),
        ..Default::default()
    }
    .encode_to_vec();
    let mut bytes = b"ORC".to_vec();
    bytes.extend_from_slice(footer);
    bytes.extend_from_slice(&postscript);
    bytes.push(postscript.len() as u8);
    bytes
}

pub fn assert_refused(dir: &Path, name: &str, bytes: &[u8], kind: &str, text: &str) {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write ORC fixture");
    let outcome = std::panic::catch_unwind(|| {
        let options = options_for(OutputFormat::Csv);
        iqleb_core::convert(&path, &path.with_extension("csv"), &options, |_| {})
    });
    let error = outcome
        .unwrap_or_else(|_| panic!("{name} panicked"))
        .expect_err(name);
    assert_eq!(error.kind(), kind, "{name}: {error}");
    let text_matches = error.to_string().ends_with(text)
        || (text == UNDECODABLE
            && error
                .to_string()
                .ends_with("; the file is probably damaged"));
    assert!(text_matches, "{name}: {error}");
}

fn assert_damaged_blocks_refused(codec: Codec) {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_orc();
    let corrupt = recompress(&plain, codec, |bytes| {
        framed(&vec![0xff; codec.compress(bytes).len()])
    });
    let truncated = recompress(&plain, codec, |bytes| {
        let compressed = codec.compress(bytes);
        framed(&compressed[..compressed.len() / 2])
    });
    let footer = codec.compress(&vec![7u8; 4096]);
    let truncated_footer = tail_only(&framed(&footer[..footer.len() / 2]), codec);
    let corrupt_footer = tail_only(&framed(&[0xff; 32]), codec);
    for (name, bytes) in [
        ("corrupt_streams", corrupt),
        ("truncated_streams", truncated),
        ("truncated_footer", truncated_footer),
        ("corrupt_footer", corrupt_footer),
    ] {
        assert_refused(
            dir.path(),
            &format!("{codec:?}_{name}.orc"),
            &bytes,
            "invalid-data",
            UNDECODABLE,
        );
    }
}

#[test]
fn lz4_and_snappy_compressed_orc_files_convert() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_orc();
    for codec in [Codec::Lz4, Codec::Snappy] {
        let path = dir.path().join(format!("{codec:?}.orc"));
        std::fs::write(&path, recompress(&plain, codec, |bytes| codec.block(bytes))).unwrap();
        let info = inspect(&path);
        assert_eq!(info.row_count, Some(500), "{codec:?}");
        assert_eq!(info.sample[3][1].as_deref(), Some("row 3"), "{codec:?}");
        let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
        assert_eq!(csv.lines().count(), 501, "{codec:?}");
        assert!(csv.lines().any(|line| line == "499,row 2"), "{codec:?}");
    }
}

#[test]
fn an_lz4_footer_block_decompressing_above_the_metadata_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bomb = Codec::Lz4.block(&vec![0u8; METADATA_LIMIT + 1]);
    assert_refused(
        dir.path(),
        "lz4_bomb.orc",
        &tail_only(&bomb, Codec::Lz4),
        "invalid-data",
        UNDECODABLE,
    );
}

#[test]
fn a_snappy_footer_block_declaring_more_than_the_metadata_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bomb = Codec::Snappy.block(&vec![0u8; METADATA_LIMIT + 1]);
    assert_refused(
        dir.path(),
        "snappy_bomb.orc",
        &tail_only(&bomb, Codec::Snappy),
        "invalid-data",
        SNAPPY_SAFETY,
    );
}

#[test]
fn corrupt_or_truncated_lz4_blocks_are_refused() {
    assert_damaged_blocks_refused(Codec::Lz4);
}

#[test]
fn corrupt_or_truncated_snappy_blocks_are_refused() {
    assert_damaged_blocks_refused(Codec::Snappy);
}

const SNAPPY_SAFETY: &str =
    "expected ORC file: ORC footer's Snappy block declares a size above the safety limit";

fn varint(mut value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

fn snappy_zeros(len: usize) -> Vec<u8> {
    let mut out = varint(len);
    out.extend([0, 0]);
    let mut left = len - 1;
    while left > 0 {
        let run = left.min(64);
        out.push((((run - 1) << 2) | 2) as u8);
        out.extend(1u16.to_le_bytes());
        left -= run;
    }
    out
}

fn lz4_zeros(len: usize) -> Vec<u8> {
    let extra = (len - 6) - 4 - 15;
    let mut out = vec![0x1F, 0];
    out.extend(1u16.to_le_bytes());
    out.extend(vec![0xFF; extra / 255]);
    out.push((extra % 255) as u8);
    out.push(0x50);
    out.extend([0; 5]);
    out
}

#[test]
fn a_snappy_footer_block_of_exactly_the_metadata_limit_passes_the_size_check() {
    let dir = tempfile::tempdir().unwrap();
    for (name, len, text) in [
        ("snappy_below.orc", METADATA_LIMIT - 1, UNDECODABLE),
        ("snappy_at.orc", METADATA_LIMIT, UNDECODABLE),
        ("snappy_over.orc", METADATA_LIMIT + 1, SNAPPY_SAFETY),
    ] {
        let bytes = tail_only(&framed(&snappy_zeros(len)), Codec::Snappy);
        assert_refused(dir.path(), name, &bytes, "invalid-data", text);
    }
}

#[test]
fn an_lz4_footer_block_of_exactly_the_metadata_limit_passes_the_size_check() {
    let dir = tempfile::tempdir().unwrap();
    for (name, len, text) in [
        ("lz4_below.orc", METADATA_LIMIT - 1, UNDECODABLE),
        ("lz4_at.orc", METADATA_LIMIT, UNDECODABLE),
        ("lz4_over.orc", METADATA_LIMIT + 1, UNDECODABLE),
    ] {
        let bytes = tail_only(&framed(&lz4_zeros(len)), Codec::Lz4);
        assert_refused(dir.path(), name, &bytes, "invalid-data", text);
    }
}

#[test]
fn a_compressed_stream_ending_in_an_empty_chunk_converts() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_orc();
    let bytes = recompress(&plain, Codec::Lz4, |stream| {
        let mut block = Codec::Lz4.block(stream);
        block.extend([1, 0, 0]);
        block
    });
    let path = dir.path().join("empty_chunk.orc");
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(inspect(&path).row_count, Some(500));
    let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    assert_eq!(csv.lines().count(), 501);
}

#[test]
fn a_compressed_stream_ending_in_a_partial_chunk_header_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let plain = plain_orc();
    for trailing in [1usize, 2] {
        let bytes = recompress(&plain, Codec::Lz4, |stream| {
            let mut block = Codec::Lz4.block(stream);
            block.extend(vec![0u8; trailing]);
            block
        });
        assert_refused(
            dir.path(),
            &format!("partial_header_{trailing}.orc"),
            &bytes,
            "invalid-data",
            UNDECODABLE,
        );
    }
}
