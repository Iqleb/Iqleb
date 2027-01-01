use orc_rust::proto::column_encoding::Kind as EncodingKind;
use orc_rust::proto::r#type::Kind;
use orc_rust::proto::stream::Kind as StreamKind;
use orc_rust::proto::{
    ColumnEncoding, Footer, PostScript, Stream, StripeFooter, StripeInformation, Type,
};
use prost::Message;
use std::path::Path;

pub struct OrcReaderSeed(pub u64);

impl OrcReaderSeed {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn types(columns: usize, seed: u64) -> Vec<Type> {
    let mut seeded = OrcReaderSeed(seed);
    let mut all = vec![Type {
        kind: Some(Kind::Struct as i32),
        subtypes: (1..=columns as u32).collect(),
        field_names: (0..columns).map(|at| format!("c{at}")).collect(),
        ..Default::default()
    }];
    for _ in 0..columns {
        let kind = match seeded.next() % 3 {
            0 => Kind::Long,
            1 => Kind::Int,
            _ => Kind::Double,
        };
        all.push(Type {
            kind: Some(kind as i32),
            ..Default::default()
        });
    }
    all
}

pub fn write_fixed_width_file(path: &Path, columns: usize, seed: u64) {
    let streams: Vec<Stream> = (1..=columns as u32)
        .map(|column| Stream {
            kind: Some(StreamKind::Data as i32),
            column: Some(column),
            length: Some(1),
        })
        .collect();
    let stripe_footer = StripeFooter {
        streams,
        columns: (0..=columns)
            .map(|_| ColumnEncoding {
                kind: Some(EncodingKind::DirectV2 as i32),
                dictionary_size: None,
                bloom_encoding: None,
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec();
    let mut body = b"ORC".to_vec();
    body.extend(std::iter::repeat_n(0u8, columns));
    body.extend_from_slice(&stripe_footer);
    let footer = Footer {
        header_length: Some(3),
        content_length: Some((columns + stripe_footer.len()) as u64),
        stripes: vec![StripeInformation {
            offset: Some(3),
            index_length: Some(0),
            data_length: Some(columns as u64),
            footer_length: Some(stripe_footer.len() as u64),
            number_of_rows: Some(1),
            ..Default::default()
        }],
        types: types(columns, seed),
        number_of_rows: Some(1),
        ..Default::default()
    }
    .encode_to_vec();
    let postscript = PostScript {
        footer_length: Some(footer.len() as u64),
        compression: Some(0),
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
