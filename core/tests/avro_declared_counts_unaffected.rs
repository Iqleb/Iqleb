use super::avro_declared_counts::{
    convert_jsonl, in_child_with_budget, nested_payload, nested_schema,
};
use super::avro_support::write_raw_ocf;

#[test]
fn small_declared_counts_convert_unchanged() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("small.avro");
    write_raw_ocf(
        &path,
        &nested_schema(r#""null""#),
        1,
        &nested_payload(3, 2, &[]),
    );
    assert_eq!(
        convert_jsonl(&path).unwrap(),
        "{\"v\":[[null,null],[null,null],[null,null]]}\n"
    );
}

#[test]
fn counts_are_charged_per_batch_of_rows_not_across_the_file() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rows.avro");
    let rows = 20_000u64;
    let payload: Vec<u8> = (0..rows).flat_map(|_| nested_payload(2, 50, &[])).collect();
    write_raw_ocf(&path, &nested_schema(r#""null""#), rows, &payload);
    assert_eq!(convert_jsonl(&path).unwrap().lines().count() as u64, rows);
}

#[test]
fn items_that_carry_bytes_are_not_charged() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bytes.avro");
    write_raw_ocf(
        &path,
        &nested_schema(r#""boolean""#),
        1,
        &nested_payload(1100, 1000, &[0]),
    );
    convert_jsonl(&path).unwrap();
}

#[test]
fn records_with_a_field_that_carries_bytes_are_not_charged() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("records.avro");
    let item = r#"{"type":"record","name":"Pair","fields":[{"name":"a","type":"null"},{"name":"b","type":"string"}]}"#;
    write_raw_ocf(
        &path,
        &nested_schema(item),
        1,
        &nested_payload(400, 1000, &[0]),
    );
    convert_jsonl(&path).unwrap();
}
