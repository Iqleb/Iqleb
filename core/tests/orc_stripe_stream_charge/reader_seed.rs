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
pub const BLOCK: usize = 256 * 1024;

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

pub fn repeated(count: u64, value: u64) -> Vec<u8> {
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

pub fn deflated(plain: &[u8]) -> Vec<u8> {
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
            kind: Some(Kind::Long as i32),
            ..Default::default()
        },
    ]
}

fn silence(plain: &[u8], trailing: usize) -> Vec<u8> {
    let mut packed = deflated(plain);
    let quiet = deflated(&[0; BLOCK]);
    for _ in 0..trailing / BLOCK {
        packed.extend_from_slice(&quiet);
    }
    packed
}

fn all_null(rows: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut left = rows.div_ceil(8) as usize;
    while left >= 3 {
        let run = left.min(130);
        out.extend_from_slice(&[(run - 3) as u8, 0]);
        left -= run;
    }
    if left > 0 {
        out.push(0u8.wrapping_sub(left as u8));
        out.extend(std::iter::repeat_n(0, left));
    }
    out
}

pub struct Shape {
    pub stripes: usize,
    pub rows: u64,
    pub present_trailing: Option<usize>,
    pub footer_trailing: usize,
    pub seed: u64,
}

pub fn finish(path: &Path, mut body: Vec<u8>, footer: Vec<u8>) {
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

pub fn write_file(path: &Path, shape: &Shape) {
    let mut seeded = OrcReaderSeed(shape.seed);
    let rows = shape.rows;
    let (column_streams, column_bytes) = match shape.present_trailing {
        Some(trailing) => {
            let present = silence(&all_null(rows), trailing);
            (
                vec![(Some(StreamKind::Present), present.len())],
                vec![present],
            )
        }
        None => {
            let values = deflated(&repeated(rows, seeded.next() & 0x7f));
            (vec![(Some(StreamKind::Data), values.len())], vec![values])
        }
    };
    let streams: Vec<Stream> = column_streams
        .iter()
        .map(|(kind, length)| Stream {
            kind: kind.map(|kind| kind as i32),
            column: Some(1),
            length: Some(*length as u64),
        })
        .collect();
    let mut footer_plain = StripeFooter {
        streams,
        columns: (0..2)
            .map(|_| ColumnEncoding {
                kind: Some(EncodingKind::DirectV2 as i32),
                dictionary_size: None,
                bloom_encoding: None,
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec();
    footer_plain.resize(footer_plain.len() + shape.footer_trailing, 0);
    let stripe_footer = deflated(&footer_plain);
    let data: Vec<u8> = column_bytes.concat();
    let data_length = data.len() as u64;
    let stripe_length = data_length + stripe_footer.len() as u64;
    let mut body = b"ORC".to_vec();
    for _ in 0..shape.stripes {
        body.extend_from_slice(&data);
        body.extend_from_slice(&stripe_footer);
    }
    let stripes = shape.stripes as u64;
    let footer = deflated(
        &Footer {
            header_length: Some(3),
            content_length: Some(stripe_length * stripes),
            stripes: (0..stripes)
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
            number_of_rows: Some(rows * stripes),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    finish(path, body, footer);
}
