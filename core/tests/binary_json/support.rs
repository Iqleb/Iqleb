use crate::common::options::options_for;
use iqleb_core::{convert, IqlebError, OutputFormat};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const BINARY_FORMATS: [OutputFormat; 3] = [
    OutputFormat::Msgpack,
    OutputFormat::Bson,
    OutputFormat::Cbor,
];

pub fn try_convert(input: &Path, to: OutputFormat) -> Result<PathBuf, IqlebError> {
    let output = input.with_extension(format!("out.{}", to.extension()));
    let options = options_for(to);
    convert(input, &output, &options, |_| {}).map(|_| output)
}

pub fn convert_ok(input: &Path, to: OutputFormat) -> PathBuf {
    try_convert(input, to).expect("conversion should succeed")
}

pub fn refusal(input: &Path) -> String {
    try_convert(input, OutputFormat::Jsonl)
        .expect_err("the input should be refused")
        .to_string()
}

pub fn rows(input: &Path) -> Vec<Value> {
    let output = convert_ok(input, OutputFormat::Jsonl);
    std::fs::read_to_string(output)
        .expect("read output")
        .lines()
        .map(|line| serde_json::from_str(line).expect("output line is JSON"))
        .collect()
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write fixture");
    path
}

pub fn column_types(input: &Path) -> Vec<(String, String)> {
    iqleb_core::inspect(input, None)
        .expect("inspect should succeed")
        .columns
        .iter()
        .map(|column| (column.name.clone(), column.ui_type.to_string()))
        .collect()
}

pub fn mp_str(text: &str) -> Vec<u8> {
    let mut out = if text.len() < 32 {
        vec![0xa0 | text.len() as u8]
    } else {
        vec![0xd9, text.len() as u8]
    };
    out.extend_from_slice(text.as_bytes());
    out
}

pub fn mp_map(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0x80 | entries.len() as u8];
    for (key, value) in entries {
        out.extend(mp_str(key));
        out.extend_from_slice(value);
    }
    out
}

pub fn mp_array(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0x90 | items.len() as u8];
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

pub fn cb_head(major: u8, value: u64) -> Vec<u8> {
    let major = major << 5;
    match value {
        0..=23 => vec![major | value as u8],
        24..=0xff => vec![major | 24, value as u8],
        0x100..=0xffff => [vec![major | 25], (value as u16).to_be_bytes().to_vec()].concat(),
        _ => [vec![major | 26], (value as u32).to_be_bytes().to_vec()].concat(),
    }
}

pub fn cb_text(text: &str) -> Vec<u8> {
    [cb_head(3, text.len() as u64), text.as_bytes().to_vec()].concat()
}

pub fn cb_map(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = cb_head(5, entries.len() as u64);
    for (key, value) in entries {
        out.extend(cb_text(key));
        out.extend_from_slice(value);
    }
    out
}

pub fn cb_array(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = cb_head(4, items.len() as u64);
    for item in items {
        out.extend_from_slice(item);
    }
    out
}

pub fn bson_doc(elements: &[(u8, &str, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, name, value) in elements {
        body.push(*kind);
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        body.extend_from_slice(value);
    }
    body.push(0);
    let mut out = (body.len() as i32 + 4).to_le_bytes().to_vec();
    out.extend(body);
    out
}

pub fn bson_string(text: &str) -> Vec<u8> {
    let mut out = (text.len() as i32 + 1).to_le_bytes().to_vec();
    out.extend_from_slice(text.as_bytes());
    out.push(0);
    out
}
