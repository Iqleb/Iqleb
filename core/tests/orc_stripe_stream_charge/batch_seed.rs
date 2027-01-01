use orc_rust::proto::column_encoding::Kind as EncodingKind;
use orc_rust::proto::r#type::Kind;
use orc_rust::proto::stream::Kind as StreamKind;
use orc_rust::proto::{ColumnEncoding, Footer, Stream, StripeFooter, StripeInformation, Type};
use prost::Message;
use std::path::Path;

use super::reader_seed::{deflated, finish, repeated};

#[derive(Clone, Copy)]
pub enum Layout {
    Dictionary,
    Direct { columns: usize },
    ListedDictionary { elements: u64 },
    BesideShortDictionary,
    ListedEntries { entries: u64, width: u64 },
    Alternate { form: u8 },
}

pub struct Text {
    pub rows: u64,
    pub width: usize,
    pub layout: Layout,
    pub broken_tail: Option<i32>,
}

struct Column {
    kind: EncodingKind,
    dictionary_size: Option<u32>,
    streams: Vec<(StreamKind, Vec<u8>)>,
}

fn plain(streams: Vec<(StreamKind, Vec<u8>)>) -> Column {
    Column {
        kind: EncodingKind::DirectV2,
        dictionary_size: None,
        streams,
    }
}

fn dictionary(values: u64, width: usize) -> Column {
    Column {
        kind: EncodingKind::DictionaryV2,
        dictionary_size: Some(1),
        streams: vec![
            (StreamKind::Data, repeated(values, 0)),
            (StreamKind::DictionaryData, vec![b'a'; width]),
            (StreamKind::Length, single_v2(width as u64)),
        ],
    }
}

fn leaf(kind: Kind) -> Type {
    Type {
        kind: Some(kind as i32),
        ..Default::default()
    }
}

fn nest(kind: Kind, subtypes: Vec<u32>, names: usize) -> Type {
    Type {
        kind: Some(kind as i32),
        subtypes,
        field_names: (0..names).map(|at| format!("c{at}")).collect(),
        ..Default::default()
    }
}

fn alternate(form: u8, rows: u64, width: usize) -> Column {
    let size = width as u32;
    let (kind, entries, data, lengths) = match form {
        0 => {
            let mut lengths = vec![0xff];
            for at in 0..9 {
                lengths.push(0x80 | ((u64::from(size) >> (7 * at)) & 0x7f) as u8);
            }
            lengths.push(2);
            (EncodingKind::Dictionary, 1, width, lengths)
        }
        1 => {
            let mut lengths = vec![0x80 | (23 << 1), 0, 0, 1, 0];
            lengths.extend_from_slice(&size.to_be_bytes()[1..]);
            lengths.push(0xc0);
            (EncodingKind::DictionaryV2, 1, width, lengths)
        }
        _ => {
            let mut lengths = vec![0xc0 | (24 << 1), 2];
            let mut base = size;
            while base >= 0x80 {
                lengths.push((base & 0x7f) as u8 | 0x80);
                base >>= 7;
            }
            lengths.extend_from_slice(&[base as u8, 0]);
            lengths.extend_from_slice(&(size << 6).to_be_bytes());
            (EncodingKind::DictionaryV2, 3, 2 * width, lengths)
        }
    };
    let indices = if kind == EncodingKind::Dictionary {
        (0..rows)
            .step_by(130)
            .flat_map(|at| [(rows - at).min(130) as u8 - 3, 0, 0])
            .collect()
    } else {
        repeated(rows, 0)
    };
    Column {
        kind,
        dictionary_size: Some(entries),
        streams: vec![
            (StreamKind::Data, indices),
            (StreamKind::DictionaryData, vec![b'a'; data]),
            (StreamKind::Length, lengths),
        ],
    }
}

fn layout(text: &Text) -> (Vec<Type>, Vec<Column>) {
    let rows = text.rows;
    let root = plain(Vec::new());
    match text.layout {
        Layout::Dictionary => (
            vec![nest(Kind::Struct, vec![1], 1), leaf(Kind::String)],
            vec![root, dictionary(rows, text.width)],
        ),
        Layout::Alternate { form } => (
            vec![nest(Kind::Struct, vec![1], 1), leaf(Kind::String)],
            vec![root, alternate(form, rows, text.width)],
        ),
        Layout::Direct { columns } => {
            let mut types = vec![nest(Kind::Struct, (1..=columns as u32).collect(), columns)];
            let mut built = vec![root];
            for _ in 0..columns {
                types.push(leaf(Kind::String));
                built.push(plain(vec![
                    (StreamKind::Data, vec![b'a'; text.width * rows as usize]),
                    (StreamKind::Length, repeated(rows, text.width as u64)),
                ]));
            }
            (types, built)
        }
        Layout::BesideShortDictionary => {
            let mut short = dictionary(rows, 1);
            short.dictionary_size = Some(2);
            (
                vec![
                    nest(Kind::Struct, vec![1, 2], 2),
                    leaf(Kind::String),
                    leaf(Kind::String),
                ],
                vec![root, dictionary(rows, text.width), short],
            )
        }
        Layout::ListedEntries { entries, width } => (
            vec![
                nest(Kind::Struct, vec![1], 1),
                nest(Kind::List, vec![2], 0),
                leaf(Kind::String),
            ],
            vec![
                root,
                plain(vec![(StreamKind::Length, repeated(rows, 1))]),
                Column {
                    kind: EncodingKind::DictionaryV2,
                    dictionary_size: Some(entries as u32),
                    streams: vec![
                        (StreamKind::Data, repeated(rows, 0)),
                        (StreamKind::DictionaryData, vec![b'a'; text.width]),
                        (StreamKind::Length, repeated(entries, width)),
                    ],
                },
            ],
        ),
        Layout::ListedDictionary { elements } => (
            vec![
                nest(Kind::Struct, vec![1], 1),
                nest(Kind::List, vec![2], 0),
                leaf(Kind::String),
            ],
            vec![
                root,
                plain(vec![(StreamKind::Length, repeated(rows, elements))]),
                dictionary(rows * elements, text.width),
            ],
        ),
    }
}

fn single_v2(value: u64) -> Vec<u8> {
    let mut out = vec![0x40 | (27 << 1), 0];
    out.extend_from_slice(&(value as u32).to_be_bytes());
    out
}

pub fn write_file(path: &Path, text: &Text) {
    let (types, columns) = layout(text);
    let mut streams = Vec::new();
    let mut data = Vec::new();
    for (at, column) in columns.iter().enumerate() {
        for (kind, bytes) in &column.streams {
            let mut packed = deflated(bytes);
            if at > 0 && text.broken_tail == Some(*kind as i32) {
                packed.extend_from_slice(&[8, 0, 0, 0xff, 0xff, 0xff, 0xff]);
            }
            streams.push(Stream {
                kind: Some(*kind as i32),
                column: Some(at as u32),
                length: Some(packed.len() as u64),
            });
            data.extend(packed);
        }
    }
    let stripe_footer = deflated(
        &StripeFooter {
            streams,
            columns: columns
                .iter()
                .map(|column| ColumnEncoding {
                    kind: Some(column.kind as i32),
                    dictionary_size: column.dictionary_size,
                    bloom_encoding: None,
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let data_length = data.len() as u64;
    let length = data_length + stripe_footer.len() as u64;
    let footer = deflated(
        &Footer {
            header_length: Some(3),
            content_length: Some(length),
            stripes: vec![StripeInformation {
                offset: Some(3),
                index_length: Some(0),
                data_length: Some(data_length),
                footer_length: Some(stripe_footer.len() as u64),
                number_of_rows: Some(text.rows),
                ..Default::default()
            }],
            types,
            number_of_rows: Some(text.rows),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let mut body = b"ORC".to_vec();
    body.extend(data);
    body.extend(stripe_footer);
    finish(path, body, footer);
}
