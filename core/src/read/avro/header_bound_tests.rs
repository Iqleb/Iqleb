use super::oversized::{declared_over_budget, MAX_DECLARED_ELEMENTS, WALK_STEPS};
use super::reader_scaling_tests::{long, write_file};
use apache_avro::types::Value;
use std::path::Path;

const SCHEMA: &str = r#"{"type":"record","name":"Row","fields":[{"name":"grid","type":{"type":"array","items":{"type":"array","items":"boolean"}}}]}"#;

fn rows_payload(rows: u64, outer: u64, inner: u64) -> Vec<u8> {
    let mut payload = Vec::new();
    for _ in 0..rows {
        long(&mut payload, outer);
        for _ in 0..outer {
            long(&mut payload, inner);
            payload.extend((0..inner).map(|item| (item % 2) as u8));
            long(&mut payload, 0);
        }
        long(&mut payload, 0);
    }
    payload
}

fn one_row_payload_of(length: u64) -> Vec<u8> {
    let encoded_len = |value: u64| {
        let mut encoded = Vec::new();
        long(&mut encoded, value);
        encoded.len() as u64
    };
    let inner = (length - 16..length)
        .find(|&inner| inner + encoded_len(inner) + 3 == length)
        .unwrap();
    let payload = rows_payload(1, 1, inner);
    assert_eq!(payload.len() as u64, length);
    payload
}

fn header_charge(payload: &[u8]) -> u64 {
    let entry = size_of::<(String, Value)>() as u64;
    payload.len() as u64 * (2 * entry + "grid".len() as u64)
}

fn walked(dir: &Path, name: &str, rows: u64, payload: &[u8], limit: u64) -> bool {
    let path = dir.join(name);
    write_file(&path, SCHEMA, &[(rows, payload)]);
    WALK_STEPS.with(|steps| steps.set(0));
    assert_eq!(declared_over_budget(&path, limit), None);
    WALK_STEPS.with(|steps| steps.get()) > 0
}

#[test]
fn valid_nested_booleans_within_a_large_budget_are_not_walked() {
    let dir = tempfile::tempdir().unwrap();
    let payload = rows_payload(8192, 8, 16);
    assert!(header_charge(&payload) > MAX_DECLARED_ELEMENTS);
    assert!(!walked(dir.path(), "batch.avro", 8192, &payload, 1 << 30));
}

#[test]
fn a_header_charge_at_the_limit_is_not_walked_and_one_above_is() {
    let dir = tempfile::tempdir().unwrap();
    let payload = rows_payload(64, 4, 8);
    let charge = header_charge(&payload);
    assert!(!walked(dir.path(), "at.avro", 64, &payload, charge));
    assert!(walked(dir.path(), "above.avro", 64, &payload, charge - 1));
}

#[test]
fn a_header_charge_at_the_item_cap_in_bytes_is_not_walked_and_one_byte_more_is() {
    let dir = tempfile::tempdir().unwrap();
    let entry = 2 * size_of::<(String, Value)>() as u64 + "grid".len() as u64;
    let largest = MAX_DECLARED_ELEMENTS * size_of::<Value>() as u64 / entry;
    let at = one_row_payload_of(largest);
    let above = one_row_payload_of(largest + 1);
    assert!(!walked(dir.path(), "at-cap.avro", 1, &at, u64::MAX));
    assert!(walked(dir.path(), "above-cap.avro", 1, &above, u64::MAX));
}
