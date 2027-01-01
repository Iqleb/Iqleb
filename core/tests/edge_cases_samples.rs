use std::io::Write;

use apache_avro::{types::Record, Schema, Writer};
use iqleb_core::OutputFormat;

use crate::common::edge_cases::run;
use crate::images::raw_builder;

pub const BOOK: [(&str, &str); 4] = [
    ("mimetype", "application/epub+zip"),
    (
        "META-INF/container.xml",
        r#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
    ),
    (
        "book.opf",
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata/><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#,
    ),
    (
        "a.xhtml",
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>words</p></body></html>"#,
    ),
];

fn zip_of<'a>(entries: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in entries {
        writer.start_file(name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub fn book(entries: &[(&str, &str)]) -> Vec<u8> {
    zip_of(entries.iter().map(|(name, data)| (*name, data.as_bytes())))
}

pub fn bitmap(side: u32) -> Vec<u8> {
    let pixels = side * side * 3;
    let mut bytes = b"BM".to_vec();
    for value in [54 + pixels, 0, 54, 40, side, side] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    bytes.extend((0..pixels).map(|value| (value * 7) as u8));
    bytes
}

pub fn wave() -> Vec<u8> {
    let data: Vec<u8> = (0..256u16).flat_map(u16::to_le_bytes).collect();
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    for value in [1u16, 1] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&8000u32.to_le_bytes());
    bytes.extend_from_slice(&16000u32.to_le_bytes());
    for value in [2u16, 16] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&data);
    bytes
}

pub fn from_bitmap(to: OutputFormat) -> Vec<u8> {
    run("seed.bmp", &bitmap(8), to).output
}

pub fn from_csv(to: OutputFormat) -> Vec<u8> {
    run("seed.csv", b"id,name\n1,alice\n2,bob\n", to).output
}

pub fn from_wav(to: OutputFormat) -> Vec<u8> {
    run("seed.wav", &wave(), to).output
}

pub fn from_zip(to: OutputFormat) -> Vec<u8> {
    let seed = zip_of([("alice.txt", b"alice and bob\n".as_slice())]);
    run("seed.zip", &seed, to).output
}

pub fn comic() -> Vec<u8> {
    let seed = zip_of([("page.bmp", bitmap(8).as_slice())]);
    run("seed.zip", &seed, OutputFormat::SevenZ).output
}

pub fn avro_records() -> Vec<u8> {
    let schema =
        Schema::parse_str(r#"{"type":"record","name":"r","fields":[{"name":"id","type":"long"}]}"#)
            .unwrap();
    let mut writer = Writer::new(&schema, Vec::new()).unwrap();
    for id in 0..3i64 {
        let mut record = Record::new(&schema).unwrap();
        record.put("id", id);
        writer.append_value(record).unwrap();
    }
    writer.into_inner().unwrap()
}

pub fn photoshop() -> Vec<u8> {
    let mut bytes = b"8BPS".to_vec();
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&[0; 6]);
    bytes.extend_from_slice(&3u16.to_be_bytes());
    bytes.extend_from_slice(&8u32.to_be_bytes());
    bytes.extend_from_slice(&8u32.to_be_bytes());
    bytes.extend_from_slice(&8u16.to_be_bytes());
    bytes.extend_from_slice(&3u16.to_be_bytes());
    bytes.extend_from_slice(&[0; 14]);
    bytes.extend((0..192u8).map(|value| value.wrapping_mul(7)));
    bytes
}

pub fn camera_raw() -> Vec<u8> {
    raw_builder::Raw {
        sensor: Some((8, 8)),
        ..raw_builder::Raw::new(vec![raw_builder::jpeg(8, 8, 5)])
    }
    .bytes()
}

pub fn database() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("seed.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch("create table t(id integer, name text); insert into t values (1, 'a');")
        .unwrap();
    drop(connection);
    std::fs::read(path).unwrap()
}
