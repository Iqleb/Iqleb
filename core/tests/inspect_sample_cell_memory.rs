#![cfg(target_os = "linux")]

use crate::common::ipc_file::ipc_file;
use crate::common::parquet_footer::parquet_bytes;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use apache_avro::types::Value as AvroValue;
use apache_avro::{Schema as AvroSchema, Writer as AvroWriter};
use arrow::array::{ArrayRef, Int8Array, ListArray, RecordBatch};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::inspect;
use orc_rust::proto::{self, r#type::Kind};
use prost::Message;

const CHILD_PATH: &str = "IQLEB_SAMPLE_CELL_CHILD_PATH";
const ADDRESS_SPACE_KIB: u64 = 640 * 1024;
const ELEMENTS: usize = 6_000_000;
const TEXT_ELEMENTS: usize = 8_000_000;
const TEXT_ADDRESS_SPACE_KIB: u64 = 1280 * 1024;
const AVRO_ELEMENTS: usize = 1_000_000;

fn write_text(dir: &Path, name: &str, head: &str, tail: &str) -> PathBuf {
    let path = dir.join(name);
    let body = vec!["1"; TEXT_ELEMENTS].join(",");
    std::fs::write(&path, format!("{head}{{\"a\":[{body}]}}{tail}")).unwrap();
    path
}

fn list_batch() -> RecordBatch {
    let item = Arc::new(Field::new("item", DataType::Int8, true));
    let values: ArrayRef = Arc::new(Int8Array::from(vec![1i8; ELEMENTS]));
    let offsets = OffsetBuffer::from_lengths([ELEMENTS]);
    let list: ArrayRef = Arc::new(ListArray::new(item.clone(), offsets, values, None));
    let schema = Arc::new(Schema::new(vec![Field::new(
        "a",
        DataType::List(item),
        true,
    )]));
    RecordBatch::try_new(schema, vec![list]).unwrap()
}

fn write_parquet(dir: &Path) -> PathBuf {
    let path = dir.join("cell.parquet");
    let batch = list_batch();
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    path
}

fn write_arrow(dir: &Path) -> PathBuf {
    let path = dir.join("cell.arrow");
    let batch = list_batch();
    std::fs::write(&path, ipc_file(&batch)).unwrap();
    path
}

fn byte_runs(count: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut left = count;
    while left > 0 {
        let run = if left >= 133 { 130 } else { left };
        out.extend([(run - 3) as u8, 1]);
        left -= run;
    }
    out
}

fn write_orc(dir: &Path) -> PathBuf {
    let path = dir.join("cell.orc");
    let lengths = [
        0x6c,
        0x00,
        ((ELEMENTS as u32) << 1 >> 16) as u8,
        ((ELEMENTS as u32) << 1 >> 8) as u8,
        ((ELEMENTS as u32) << 1) as u8,
    ];
    let data = byte_runs(ELEMENTS);
    let node = |kind: Kind, subtypes: Vec<u32>, names: Vec<String>| proto::Type {
        kind: Some(kind as i32),
        subtypes,
        field_names: names,
        ..Default::default()
    };
    let stripe_footer = proto::StripeFooter {
        streams: vec![
            proto::Stream {
                kind: Some(proto::stream::Kind::Length as i32),
                column: Some(1),
                length: Some(lengths.len() as u64),
            },
            proto::Stream {
                kind: Some(proto::stream::Kind::Data as i32),
                column: Some(2),
                length: Some(data.len() as u64),
            },
        ],
        columns: vec![
            proto::ColumnEncoding {
                kind: Some(proto::column_encoding::Kind::Direct as i32),
                dictionary_size: None,
                bloom_encoding: None,
            },
            proto::ColumnEncoding {
                kind: Some(proto::column_encoding::Kind::DirectV2 as i32),
                dictionary_size: None,
                bloom_encoding: None,
            },
            proto::ColumnEncoding {
                kind: Some(proto::column_encoding::Kind::Direct as i32),
                dictionary_size: None,
                bloom_encoding: None,
            },
        ],
        ..Default::default()
    }
    .encode_to_vec();
    let data_length = (lengths.len() + data.len()) as u64;
    let footer = proto::Footer {
        header_length: Some(3),
        content_length: Some(3 + data_length + stripe_footer.len() as u64),
        stripes: vec![proto::StripeInformation {
            offset: Some(3),
            index_length: Some(0),
            data_length: Some(data_length),
            footer_length: Some(stripe_footer.len() as u64),
            number_of_rows: Some(1),
            ..Default::default()
        }],
        types: vec![
            node(Kind::Struct, vec![1], vec!["a".to_string()]),
            node(Kind::List, vec![2], vec![]),
            node(Kind::Byte, vec![], vec![]),
        ],
        number_of_rows: Some(1),
        ..Default::default()
    }
    .encode_to_vec();
    let postscript = proto::PostScript {
        footer_length: Some(footer.len() as u64),
        compression: Some(proto::CompressionKind::None as i32),
        version: vec![0, 12],
        metadata_length: Some(0),
        writer_version: Some(6),
        magic: Some("ORC".to_string()),
        ..Default::default()
    }
    .encode_to_vec();
    let mut bytes = b"ORC".to_vec();
    bytes.extend(lengths);
    bytes.extend(data);
    bytes.extend(stripe_footer);
    bytes.extend(footer);
    bytes.extend(&postscript);
    bytes.push(postscript.len() as u8);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn write_avro(dir: &Path) -> PathBuf {
    let path = dir.join("cell.avro");
    let schema = AvroSchema::parse_str(
        r#"{"type":"record","name":"Row","fields":[{"name":"a","type":{"type":"array","items":"int"}}]}"#,
    )
    .unwrap();
    let mut writer = AvroWriter::new(&schema, File::create(&path).unwrap()).unwrap();
    let cell = AvroValue::Array(vec![AvroValue::Int(1); AVRO_ELEMENTS]);
    writer
        .append_value(AvroValue::Record(vec![("a".to_string(), cell)]))
        .unwrap();
    writer.flush().unwrap();
    path
}

fn run_child(path: &Path, address_space_kib: u64) -> std::process::Output {
    Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -v {address_space_kib}; exec \"$0\" --exact inspect_sample_cell_memory::sample_child --nocapture"
        ))
        .arg(std::env::current_exe().unwrap())
        .env(CHILD_PATH, path)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn assert_inspects_within_the_cap(path: &Path) {
    assert_inspects_within(path, ADDRESS_SPACE_KIB);
}

fn assert_inspects_within(path: &Path, address_space_kib: u64) {
    let output = run_child(path, address_space_kib);
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        crate::common::passed_one_test(&output),
        "inspect of {} must finish under a {address_space_kib} KiB address-space cap, got {:?}:\n{log}",
        path.display(),
        output.status
    );
}

#[test]
fn sample_child() {
    let Ok(path) = std::env::var(CHILD_PATH) else {
        return;
    };
    let inspection = inspect(Path::new(&path), None).unwrap();
    let cell = inspection.sample[0][0].as_deref().unwrap();
    assert!(cell.starts_with("[1,1,1,"), "{cell}");
    assert!(cell.ends_with('…'), "{cell}");
    assert_eq!(cell.chars().count(), 257);
}

#[test]
fn inspect_json_sample_cell_stays_bounded() {
    let dir = tempfile::tempdir().unwrap();
    assert_inspects_within(
        &write_text(dir.path(), "cell.json", "[", "]"),
        TEXT_ADDRESS_SPACE_KIB,
    );
}

#[test]
fn inspect_jsonl_sample_cell_stays_bounded() {
    let dir = tempfile::tempdir().unwrap();
    assert_inspects_within(
        &write_text(dir.path(), "cell.jsonl", "", "\n"),
        TEXT_ADDRESS_SPACE_KIB,
    );
}

#[test]
fn inspect_parquet_sample_cell_stays_bounded() {
    let dir = tempfile::tempdir().unwrap();
    assert_inspects_within_the_cap(&write_parquet(dir.path()));
}

#[test]
fn inspect_arrow_sample_cell_stays_bounded() {
    let dir = tempfile::tempdir().unwrap();
    assert_inspects_within_the_cap(&write_arrow(dir.path()));
}

#[test]
fn inspect_orc_sample_cell_stays_bounded() {
    let dir = tempfile::tempdir().unwrap();
    assert_inspects_within_the_cap(&write_orc(dir.path()));
}

#[test]
fn inspect_avro_sample_cell_stays_bounded() {
    let dir = tempfile::tempdir().unwrap();
    assert_inspects_within_the_cap(&write_avro(dir.path()));
}
