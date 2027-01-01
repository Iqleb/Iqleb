#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use crate::common::address_space::cap_address_space;
use arrow::array::{Array, Int32Array, RecordBatch, RunArray, StringArray};
use arrow::datatypes::{Field, Int32Type, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const CHILD_ENV: &str = "IQLEB_DECLARED_SIZE_CHILD";
const ADDRESS_SPACE_CAP: u64 = 704 * 1024 * 1024;
const BUDGET_MB: &str = "256";
const REE_ROWS: i64 = 1000;

const BYTE_ARRAY: i32 = 6;
pub(crate) const FIXED_LEN_BYTE_ARRAY: i32 = 7;
const INT64: i32 = 2;

type Field_ = (i16, u8, Vec<u8>);

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn int(id: i16, kind: u8, value: i64) -> Field_ {
    let mut bytes = Vec::new();
    varint(zigzag(value), &mut bytes);
    (id, kind, bytes)
}

fn i32_field(id: i16, value: i32) -> Field_ {
    int(id, 5, i64::from(value))
}

fn i64_field(id: i16, value: i64) -> Field_ {
    int(id, 6, value)
}

fn text(id: i16, value: &str) -> Field_ {
    let mut bytes = Vec::new();
    varint(value.len() as u64, &mut bytes);
    bytes.extend_from_slice(value.as_bytes());
    (id, 8, bytes)
}

fn structure(fields: &[Field_]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut last = 0i16;
    for (id, kind, bytes) in fields {
        out.push(((id - last) as u8) << 4 | kind);
        out.extend_from_slice(bytes);
        last = *id;
    }
    out.push(0);
    out
}

fn nested(id: i16, fields: &[Field_]) -> Field_ {
    (id, 12, structure(fields))
}

fn list(id: i16, kind: u8, items: Vec<Vec<u8>>) -> Field_ {
    let mut bytes = vec![(items.len() as u8) << 4 | kind];
    for item in items {
        bytes.extend(item);
    }
    (id, 9, bytes)
}

pub(crate) fn rle(count: u64, value: u8) -> Vec<u8> {
    let mut out = Vec::new();
    varint(count << 1, &mut out);
    out.push(value);
    out
}

fn levels(count: u64, value: u8) -> Vec<u8> {
    let run = rle(count, value);
    let mut out = (run.len() as u32).to_le_bytes().to_vec();
    out.extend(run);
    out
}

fn schema_element(
    physical: Option<i32>,
    length: Option<i32>,
    repetition: Option<i32>,
    name: &str,
    children: Option<i32>,
) -> Vec<u8> {
    let mut fields = Vec::new();
    if let Some(physical) = physical {
        fields.push(i32_field(1, physical));
    }
    if let Some(length) = length {
        fields.push(i32_field(2, length));
    }
    if let Some(repetition) = repetition {
        fields.push(i32_field(3, repetition));
    }
    fields.push(text(4, name));
    if let Some(children) = children {
        fields.push(i32_field(5, children));
    }
    structure(&fields)
}

fn page(kind: i32, uncompressed: i32, compressed: i32, header: Field_, body: &[u8]) -> Vec<u8> {
    let mut out = structure(&[
        i32_field(1, kind),
        i32_field(2, uncompressed),
        i32_field(3, compressed),
        header,
    ]);
    out.extend_from_slice(body);
    out
}

pub(crate) fn data_page(values: i32, encoding: i32, body: &[u8]) -> Vec<u8> {
    sized_data_page(values, encoding, body.len() as i32, body)
}

pub(crate) fn sized_data_page(
    values: i32,
    encoding: i32,
    uncompressed: i32,
    body: &[u8],
) -> Vec<u8> {
    let header = nested(
        5,
        &[
            i32_field(1, values),
            i32_field(2, encoding),
            i32_field(3, 3),
            i32_field(4, 3),
        ],
    );
    page(0, uncompressed, body.len() as i32, header, body)
}

pub(crate) fn dictionary_page(values: i32, uncompressed: i32, body: &[u8]) -> Vec<u8> {
    let header = nested(7, &[i32_field(1, values), i32_field(2, 0)]);
    page(2, uncompressed, body.len() as i32, header, body)
}

pub(crate) struct Chunk {
    pub(crate) schema: Vec<Vec<u8>>,
    pub(crate) path: Vec<&'static str>,
    pub(crate) physical: i32,
    pub(crate) codec: i32,
    pub(crate) dictionary: Option<Vec<u8>>,
    pub(crate) data: Vec<u8>,
    pub(crate) values: i64,
    pub(crate) rows: i64,
}

pub(crate) fn parquet(chunk: Chunk) -> Vec<u8> {
    let mut file = b"PAR1".to_vec();
    let first = file.len() as i64;
    let dictionary_len = chunk.dictionary.as_ref().map_or(0, Vec::len) as i64;
    if let Some(dictionary) = &chunk.dictionary {
        file.extend_from_slice(dictionary);
    }
    file.extend_from_slice(&chunk.data);
    let total = dictionary_len + chunk.data.len() as i64;
    let mut meta = vec![
        i32_field(1, chunk.physical),
        list(2, 5, vec![vec![0]]),
        list(
            3,
            8,
            chunk
                .path
                .iter()
                .map(|name| {
                    let mut bytes = Vec::new();
                    varint(name.len() as u64, &mut bytes);
                    bytes.extend_from_slice(name.as_bytes());
                    bytes
                })
                .collect(),
        ),
        i32_field(4, chunk.codec),
        i64_field(5, chunk.values),
        i64_field(6, total),
        i64_field(7, total),
        i64_field(9, first + dictionary_len),
    ];
    if chunk.dictionary.is_some() {
        meta.push(i64_field(11, first));
    }
    let column = structure(&[i64_field(2, first), nested(3, &meta)]);
    let group = structure(&[
        list(1, 12, vec![column]),
        i64_field(2, total),
        i64_field(3, chunk.rows),
    ]);
    let footer = structure(&[
        i32_field(1, 1),
        list(2, 12, chunk.schema),
        i64_field(3, chunk.rows),
        list(4, 12, vec![group]),
    ]);
    file.extend_from_slice(&footer);
    file.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    file.extend_from_slice(b"PAR1");
    file
}

pub(crate) fn flat_schema(physical: i32, length: Option<i32>) -> Vec<Vec<u8>> {
    vec![
        schema_element(None, None, None, "schema", Some(1)),
        schema_element(Some(physical), length, Some(0), "a", None),
    ]
}

fn fixed_length_column(type_length: i32) -> Vec<u8> {
    parquet(Chunk {
        schema: flat_schema(FIXED_LEN_BYTE_ARRAY, Some(type_length)),
        path: vec!["a"],
        physical: FIXED_LEN_BYTE_ARRAY,
        codec: 0,
        dictionary: None,
        data: data_page(50, 0, &[0u8; 200]),
        values: 50,
        rows: 50,
    })
}

fn snappy_dictionary_column(entries: i32, uncompressed: i32) -> Vec<u8> {
    let snappy_hello = [5u8, 0x10, b'h', b'e', b'l', b'l', b'o'];
    let mut indices = vec![1u8];
    indices.extend(rle(8, 0));
    parquet(Chunk {
        schema: vec![
            schema_element(None, None, None, "schema", Some(1)),
            schema_element(Some(BYTE_ARRAY), None, Some(0), "a", None),
        ],
        path: vec!["a"],
        physical: BYTE_ARRAY,
        codec: 1,
        dictionary: Some(dictionary_page(entries, uncompressed, &snappy_hello)),
        data: data_page(8, 8, &indices),
        values: 8,
        rows: 8,
    })
}

fn list_column(values: u64) -> Vec<u8> {
    let mut body = levels(values, 1);
    body.extend(levels(values, 3));
    body.push(2);
    body.extend(rle(values, 0));
    let dictionary_values: Vec<u8> = [1i64, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
    let dictionary_header = nested(7, &[i32_field(1, 3), i32_field(2, 2)]);
    parquet(Chunk {
        schema: vec![
            schema_element(None, None, None, "schema", Some(1)),
            schema_element(None, None, Some(1), "a", Some(1)),
            schema_element(None, None, Some(2), "list", Some(1)),
            schema_element(Some(INT64), None, Some(1), "element", None),
        ],
        path: vec!["a", "list", "element"],
        physical: INT64,
        codec: 0,
        dictionary: Some(page(2, 24, 24, dictionary_header, &dictionary_values)),
        data: data_page(values as i32, 8, &body),
        values: values as i64,
        rows: 10,
    })
}

pub(crate) fn nested_list_column(values: u64) -> Vec<u8> {
    let mut runs = rle(1, 0);
    runs.extend(rle(values - 1, 2));
    let mut body = (runs.len() as u32).to_le_bytes().to_vec();
    body.extend(runs);
    body.extend(levels(values, 5));
    body.push(2);
    body.extend(rle(values, 0));
    let dictionary_values: Vec<u8> = [1i64, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
    let dictionary_header = nested(7, &[i32_field(1, 3), i32_field(2, 2)]);
    parquet(Chunk {
        schema: vec![
            schema_element(None, None, None, "schema", Some(1)),
            schema_element(None, None, Some(1), "a", Some(1)),
            schema_element(None, None, Some(2), "list", Some(1)),
            schema_element(None, None, Some(1), "element", Some(1)),
            schema_element(None, None, Some(2), "list", Some(1)),
            schema_element(Some(INT64), None, Some(1), "element", None),
        ],
        path: vec!["a", "list", "element", "list", "element"],
        physical: INT64,
        codec: 0,
        dictionary: Some(page(2, 24, 24, dictionary_header, &dictionary_values)),
        data: data_page(values as i32, 8, &body),
        values: values as i64,
        rows: 1,
    })
}

fn run_end_file(dir: &Path, rows: i64) -> PathBuf {
    let runs = Int32Array::from(vec![600, 900, 1000]);
    let values = StringArray::from(vec!["x", "y", "z"]);
    let array = RunArray::<Int32Type>::try_new(&runs, &values).unwrap();
    let schema = Arc::new(Schema::new(vec![Field::new(
        "a",
        array.data_type().clone(),
        false,
    )]));
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(array)]).unwrap();
    let path = dir.join("runs.arrow");
    let mut writer = FileWriter::try_new(std::fs::File::create(&path).unwrap(), &schema).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    let from = REE_ROWS.to_le_bytes();
    let to = rows.to_le_bytes();
    let mut patched = 0;
    let mut at = 0;
    while at + 8 <= bytes.len() {
        if bytes[at..at + 8] == from {
            bytes[at..at + 8].copy_from_slice(&to);
            patched += 1;
            at += 8;
        } else {
            at += 1;
        }
    }
    assert!(patched >= 2);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn in_child() -> bool {
    std::env::var(CHILD_ENV).is_ok()
}

fn spawn_child() {
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child under a {} MiB address-space cap did not finish cleanly ({:?}):\n{}{}",
        ADDRESS_SPACE_CAP / (1024 * 1024),
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_refused(input: &Path) {
    assert_refused_as(input, &["invalid-data", "needs-memory"]);
}

fn assert_refused_as(input: &Path, kinds: &[&str]) {
    cap_address_space(ADDRESS_SPACE_CAP);
    let dir = input.parent().unwrap();
    let inspected = inspect(input, None).expect_err("inspect must refuse");
    let converted = convert(
        input,
        &dir.join("out.csv"),
        &ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        },
        |_| {},
    )
    .expect_err("convert must refuse");
    for error in [inspected, converted] {
        assert!(kinds.contains(&error.kind()), "unexpected refusal {error}");
    }
    let leftovers: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("iqleb-tmp"))
        .collect();
    assert!(leftovers.is_empty(), "left behind {leftovers:?}");
}

fn refuses(name: &str, bytes: Vec<u8>) {
    if !in_child() {
        return spawn_child();
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::write(&input, bytes).unwrap();
    assert_refused(&input);
}

fn refuses_for_memory(name: &str, bytes: Vec<u8>) {
    if !in_child() {
        return spawn_child();
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::write(&input, bytes).unwrap();
    assert_refused_as(&input, &["needs-memory"]);
}

#[test]
fn a_fixed_length_column_declaring_a_two_gigabyte_value_is_refused() {
    refuses("fixed.parquet", fixed_length_column(i32::MAX));
}

#[test]
fn a_fixed_length_column_of_ordinary_width_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("fixed.parquet");
    std::fs::write(&input, fixed_length_column(4)).unwrap();
    inspect(&input, None).unwrap();
}

#[test]
fn a_dictionary_page_declaring_a_gigabyte_from_a_few_bytes_is_refused() {
    refuses(
        "dictionary.parquet",
        snappy_dictionary_column(1 << 28, 1 << 30),
    );
}

#[test]
fn a_list_column_declaring_eight_hundred_million_elements_is_refused() {
    refuses("list.parquet", list_column(800_000_000));
}

#[test]
fn a_list_column_whose_levels_fit_the_budget_but_not_its_entries_needs_memory() {
    refuses_for_memory("list.parquet", list_column(40_000_000));
}

#[test]
fn a_list_column_declaring_two_hundred_million_elements_is_refused() {
    refuses("list.parquet", list_column(200_000_000));
}

fn run_end_refusal(rows: i64) {
    if !in_child() {
        return spawn_child();
    }
    let dir = tempfile::tempdir().unwrap();
    let input = run_end_file(dir.path(), rows);
    assert_refused(&input);
}

#[test]
fn a_run_end_array_declaring_a_billion_rows_is_refused() {
    run_end_refusal(1_000_000_000);
}

#[test]
fn a_run_end_array_declaring_the_largest_batch_is_refused() {
    run_end_refusal(i64::from(i32::MAX) - 1);
}

#[test]
fn a_run_end_array_of_its_real_length_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = run_end_file(dir.path(), REE_ROWS);
    inspect(&input, None).unwrap();
}
