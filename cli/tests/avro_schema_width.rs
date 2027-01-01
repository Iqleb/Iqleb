use crate::common::{iqleb, stderr_of, write_file};
use std::path::Path;
use std::process::Output;

fn zigzag(value: i64) -> Vec<u8> {
    let mut rest = ((value << 1) ^ (value >> 63)) as u64;
    let mut bytes = Vec::new();
    loop {
        let low = (rest & 0x7f) as u8;
        rest >>= 7;
        if rest == 0 {
            bytes.push(low);
            return bytes;
        }
        bytes.push(low | 0x80);
    }
}

fn sized(bytes: &[u8]) -> Vec<u8> {
    [zigzag(bytes.len() as i64), bytes.to_vec()].concat()
}

fn container(schema: &str, values: usize) -> Vec<u8> {
    let sync = b"0123456789abcdef";
    let body = vec![2u8; values];
    [
        b"Obj\x01".to_vec(),
        zigzag(2),
        sized(b"avro.schema"),
        sized(schema.as_bytes()),
        sized(b"avro.codec"),
        sized(b"null"),
        zigzag(0),
        sync.to_vec(),
        zigzag(1),
        zigzag(body.len() as i64),
        body,
        sync.to_vec(),
    ]
    .concat()
}

fn long_fields(count: usize) -> String {
    (0..count)
        .map(|index| format!(r#"{{"name":"c{index}","type":"long"}}"#))
        .collect::<Vec<_>>()
        .join(",")
}

fn flat(fields: usize) -> String {
    let fields = long_fields(fields);
    format!(r#"{{"type":"record","name":"r","fields":[{fields}]}}"#)
}

fn nested(groups: usize, leaves: usize) -> String {
    let leaves = long_fields(leaves);
    let groups = (0..groups)
        .map(|group| {
            format!(
                r#"{{"name":"g{group}","type":{{"type":"record","name":"n{group}","fields":[{leaves}]}}}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{"type":"record","name":"r","fields":[{groups}]}}"#)
}

fn run(args: &[&str], input: &Path) -> Output {
    iqleb()
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .args(args)
        .arg(input)
        .output()
        .unwrap()
}

fn convert(input: &Path, output: &Path) -> Output {
    let output = output.to_str().unwrap();
    run(
        &["convert", "--to", "csv", "--overwrite", "-o", output],
        input,
    )
}

fn refused(schema: &str, values: usize, fields: usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "wide.avro", container(schema, values));
    let output = dir.path().join("wide.csv");
    let converted = convert(&input, &output);
    let message = stderr_of(&converted);
    assert!(!converted.status.success(), "{message}");
    assert!(message.contains(&format!("{fields} fields")), "{message}");
    assert!(message.contains("limit is 128 MiB"), "{message}");
    assert!(!output.exists());
    let inspected = run(&["inspect"], &input);
    let message = stderr_of(&inspected);
    assert!(!inspected.status.success(), "{message}");
    assert!(message.contains(&format!("{fields} fields")), "{message}");
}

#[test]
fn a_flat_schema_too_wide_for_the_budget_is_refused() {
    refused(&flat(60_000), 60_000, 60_000);
}

#[test]
fn a_nested_schema_counts_its_leaf_fields() {
    refused(&nested(600, 100), 60_000, 60_600);
}

#[test]
fn a_schema_within_the_budget_converts_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "wide.avro", container(&flat(5_000), 5_000));
    let output = dir.path().join("wide.csv");
    let converted = convert(&input, &output);
    assert!(converted.status.success(), "{}", stderr_of(&converted));
    let text = std::fs::read_to_string(&output).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next().unwrap().split(',').count(), 5_000);
    assert_eq!(lines.next().unwrap().split(',').count(), 5_000);
}
