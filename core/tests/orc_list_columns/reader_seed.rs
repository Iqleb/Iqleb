use orc_rust::proto::r#type::Kind;
use orc_rust::proto::{Footer, PostScript, Type};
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

fn node(kind: Kind, subtypes: Vec<u32>, field_names: Vec<String>) -> Type {
    Type {
        kind: Some(kind as i32),
        subtypes,
        field_names,
        ..Default::default()
    }
}

fn types(lists: usize, seed: u64) -> Vec<Type> {
    let mut seeded = OrcReaderSeed(seed);
    let mut all = vec![node(
        Kind::Struct,
        (0..lists as u32).map(|at| 1 + at * 3).collect(),
        (0..lists).map(|at| format!("c{at}")).collect(),
    )];
    for at in 0..lists as u32 {
        let leaf = if seeded.next() & 1 == 0 {
            Kind::Long
        } else {
            Kind::String
        };
        all.push(node(Kind::List, vec![2 + at * 3], Vec::new()));
        all.push(node(Kind::List, vec![3 + at * 3], Vec::new()));
        all.push(node(leaf, Vec::new(), Vec::new()));
    }
    all
}

pub fn write_list_tree_file(path: &Path, lists: usize, seed: u64) {
    let footer = Footer {
        header_length: Some(3),
        content_length: Some(0),
        types: types(lists, seed),
        number_of_rows: Some(0),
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
    let mut body = b"ORC".to_vec();
    body.extend(footer);
    body.extend_from_slice(&postscript);
    body.push(postscript.len() as u8);
    std::fs::write(path, body).unwrap();
}
