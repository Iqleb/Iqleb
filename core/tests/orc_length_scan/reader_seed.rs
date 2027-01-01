use flate2::write::DeflateEncoder;
use flate2::Compression;
use orc_rust::proto::column_encoding::Kind as EncodingKind;
use orc_rust::proto::r#type::Kind;
use orc_rust::proto::stream::Kind as StreamKind;
use orc_rust::proto::{
    ColumnEncoding, Footer, PostScript, Stream, StripeFooter, StripeInformation, Type,
};
use prost::Message;
use std::io::Write;
use std::path::Path;

const RUN: u64 = 512;
const BLOCK: usize = 256 * 1024;

pub struct OrcReaderSeed(pub u64);

impl OrcReaderSeed {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn repeated(count: u64, value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut left = count;
    while left > 0 {
        let run = left.min(RUN);
        out.push(0xc0 | (((run - 1) >> 8) as u8));
        out.push(((run - 1) & 0xff) as u8);
        varint(&mut out, value);
        out.push(0);
        left -= run;
    }
    out
}

fn deflated(plain: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for block in plain.chunks(BLOCK) {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(block).unwrap();
        let packed = encoder.finish().unwrap();
        out.extend_from_slice(&((packed.len() as u32) << 1).to_le_bytes()[..3]);
        out.extend(packed);
    }
    out
}

fn types() -> Vec<Type> {
    vec![
        Type {
            kind: Some(Kind::Struct as i32),
            subtypes: vec![1],
            field_names: vec!["c".to_string()],
            ..Default::default()
        },
        Type {
            kind: Some(Kind::List as i32),
            subtypes: vec![2],
            ..Default::default()
        },
        Type {
            kind: Some(Kind::Long as i32),
            ..Default::default()
        },
    ]
}

pub fn write_list_file(path: &Path, stripes: usize, rows: u64, trailing: usize, seed: u64) {
    let mut seeded = OrcReaderSeed(seed);
    let mut head = repeated(rows, 1);
    head.resize(head.len().div_ceil(BLOCK).max(1) * BLOCK, 0);
    let mut lengths = deflated(&head);
    let silence = deflated(&[0; BLOCK]);
    for _ in 0..trailing / BLOCK {
        lengths.extend_from_slice(&silence);
    }
    let values = deflated(&repeated(rows, seeded.next() & 0x7f));
    let streams = [
        (1, StreamKind::Length, lengths.len()),
        (2, StreamKind::Data, values.len()),
    ]
    .map(|(column, kind, length)| Stream {
        kind: Some(kind as i32),
        column: Some(column),
        length: Some(length as u64),
    });
    let stripe_footer = deflated(
        &StripeFooter {
            streams: streams.to_vec(),
            columns: (0..3)
                .map(|_| ColumnEncoding {
                    kind: Some(EncodingKind::DirectV2 as i32),
                    dictionary_size: None,
                    bloom_encoding: None,
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let data_length = (lengths.len() + values.len()) as u64;
    let stripe_length = data_length + stripe_footer.len() as u64;
    let mut body = b"ORC".to_vec();
    for _ in 0..stripes {
        body.extend_from_slice(&lengths);
        body.extend_from_slice(&values);
        body.extend_from_slice(&stripe_footer);
    }
    let footer = deflated(
        &Footer {
            header_length: Some(3),
            content_length: Some(stripe_length * stripes as u64),
            stripes: (0..stripes as u64)
                .map(|at| StripeInformation {
                    offset: Some(3 + at * stripe_length),
                    index_length: Some(0),
                    data_length: Some(data_length),
                    footer_length: Some(stripe_footer.len() as u64),
                    number_of_rows: Some(rows),
                    ..Default::default()
                })
                .collect(),
            types: types(),
            number_of_rows: Some(rows * stripes as u64),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let postscript = PostScript {
        footer_length: Some(footer.len() as u64),
        compression: Some(1),
        compression_block_size: Some(BLOCK as u64),
        version: vec![0, 12],
        metadata_length: Some(0),
        magic: Some("ORC".to_string()),
        ..Default::default()
    }
    .encode_to_vec();
    body.extend(footer);
    body.extend_from_slice(&postscript);
    body.push(postscript.len() as u8);
    std::fs::write(path, body).unwrap();
}
