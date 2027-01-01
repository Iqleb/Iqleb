use super::avro_support::{
    append_avro_bytes, append_avro_long, write_raw_ocf, write_raw_ocf_with_codec, zigzag,
    TEXT_ROW_SCHEMA,
};
use crate::common::cut_file::tag;
use crate::common::error_fields::field;
use crate::common::options::options_for;
use iqleb_core::{IqlebError, OutputFormat};
use std::path::Path;

#[test]
fn null_fixed_values_cannot_bypass_the_decoded_allocation_limit() {
    let dir = tempfile::tempdir().unwrap();
    for (name, schema) in [
        (
            "fixed",
            r#"{"type":"record","name":"Row","fields":[{"name":"value","type":["null",{"type":"fixed","name":"Wide","size":67108864}]}]}"#,
        ),
        (
            "nested",
            r#"{"type":"record","name":"Row","fields":[{"name":"value","type":["null",{"type":"record","name":"Nested","fields":[{"name":"fixed","type":{"type":"fixed","name":"Wide","size":67108864}}]}]}]}"#,
        ),
    ] {
        let path = dir.path().join(format!("null-{name}.avro"));
        write_raw_ocf(&path, schema, 1, &[0]);
        let error = iqleb_core::inspect(&path, None).unwrap_err();
        assert_eq!(error.kind(), "needs-memory", "{name}: {error}");
        assert_eq!(tag(&error), "avro-refused", "{name}: {error}");
        assert!(
            error.to_string().contains("batch safety limit"),
            "{name}: {error}"
        );
    }
}

fn text_rows_payload(rows: u64, text_bytes: usize) -> Vec<u8> {
    let mut row = Vec::new();
    append_avro_long(&mut row, 0);
    append_avro_bytes(&mut row, &vec![b'x'; text_bytes]);
    (0..rows).flat_map(|_| row.iter().copied()).collect()
}

fn deflated(payload: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(payload).unwrap();
    encoder.finish().unwrap()
}

fn refusal(path: &Path) -> IqlebError {
    iqleb_core::convert(
        path,
        &path.with_extension("jsonl"),
        &options_for(OutputFormat::Jsonl),
        |_| {},
    )
    .unwrap_err()
}

fn assert_allocation_refusal(path: &Path, size_text: Option<&str>) {
    let error = refusal(path);
    let field = |name: &str| field(&error, name);
    assert_eq!(
        field("detailTag").as_deref(),
        Some("avro-allocation-limit"),
        "{error}"
    );
    assert_eq!(field("limit").as_deref(), Some("64 MiB"), "{error}");
    assert_eq!(field("size").is_some(), size_text.is_some(), "{error}");
    let message = error.to_string();
    assert!(message.contains("64 MiB"), "{message}");
    assert!(message.contains("smaller blocks"), "{message}");
    assert!(!message.contains("apache_avro"), "{message}");
    assert!(!message.contains("max_allocation_bytes"), "{message}");
    if let Some(size_text) = size_text {
        assert!(message.contains(size_text), "{message}");
    }
}

fn assert_value_refusal(path: &Path) {
    let error = refusal(path);
    let field = |name: &str| field(&error, name);
    assert_eq!(
        field("detailTag").as_deref(),
        Some("avro-value-over-limit"),
        "{error}"
    );
    assert_eq!(field("limit").as_deref(), Some("64 MiB"), "{error}");
    assert!(
        field("size").is_some_and(|size| size.ends_with("MiB")),
        "{error}"
    );
    let message = error.to_string();
    assert!(message.contains("one Avro value"), "{message}");
    assert!(message.contains("64 MiB"), "{message}");
    assert!(!message.contains("smaller blocks"), "{message}");
    assert!(!message.contains("sync_interval"), "{message}");
}

#[test]
fn a_null_codec_block_over_the_allocation_limit_gets_an_iqleb_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("oneblock.avro");
    write_raw_ocf(
        &path,
        TEXT_ROW_SCHEMA,
        70_000,
        &text_rows_payload(70_000, 1000),
    );
    assert_allocation_refusal(&path, Some("MiB"));
}

#[test]
fn a_deflate_block_inflating_past_the_allocation_limit_gets_an_iqleb_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("oneblock-deflate.avro");
    let payload = deflated(&text_rows_payload(70_000, 1000));
    write_raw_ocf_with_codec(&path, "deflate", TEXT_ROW_SCHEMA, 70_000, &payload);
    assert_allocation_refusal(&path, None);
}

#[test]
fn a_deflate_block_of_many_one_byte_records_is_refused_with_the_block_advice() {
    const EMPTY_STRING_SCHEMA: &str =
        r#"{"type":"record","name":"R","fields":[{"name":"s","type":"string"}]}"#;
    let records: u64 = 1 << 27;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.avro");
    let payload = deflated(&vec![0u8; records as usize]);
    write_raw_ocf_with_codec(&path, "deflate", EMPTY_STRING_SCHEMA, records, &payload);
    assert_allocation_refusal(&path, None);
}

#[test]
fn a_single_string_over_the_allocation_limit_gets_an_iqleb_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("str70mb.avro");
    write_raw_ocf(&path, TEXT_ROW_SCHEMA, 1, &text_rows_payload(1, 70_000_000));
    assert_value_refusal(&path);
}

fn assert_item_count_refusal(path: &Path, items: &str) {
    let error = refusal(path);
    assert_eq!(tag(&error), "avro-refused", "{error}");
    let message = error.to_string();
    assert!(message.contains(&format!("{items} items")), "{message}");
    assert!(message.contains("array or map"), "{message}");
    assert!(!message.contains("MiB"), "{message}");
    assert!(!message.contains("one Avro value"), "{message}");
    assert!(!message.contains("string or bytes"), "{message}");
    assert!(!message.contains("smaller blocks"), "{message}");
    assert!(!message.contains("split the value"), "{message}");
}

#[test]
fn an_array_declaring_a_huge_item_count_is_not_refused_as_a_string_or_bytes_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hostile-array.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"R","fields":[{"name":"a","type":{"type":"array","items":"int"}}]}"#,
        1,
        &zigzag(1 << 40),
    );
    assert_item_count_refusal(&path, "1099511627776");
}

#[test]
fn a_map_declaring_a_huge_item_count_is_not_refused_as_a_string_or_bytes_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hostile-map.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"R","fields":[{"name":"m","type":{"type":"map","values":"int"}}]}"#,
        1,
        &zigzag(1 << 40),
    );
    assert_item_count_refusal(&path, "1099511627776");
}

#[test]
fn an_array_of_more_items_than_iqleb_reads_at_once_is_not_refused_as_a_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big-array.avro");
    let items: usize = 2_000_000;
    let mut payload = zigzag(items as i64);
    payload.extend(vec![2u8; items]);
    payload.extend(zigzag(0));
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"R","fields":[{"name":"a","type":{"type":"array","items":"int"}}]}"#,
        1,
        &payload,
    );
    assert_item_count_refusal(&path, "2000000");
}

#[test]
fn a_huge_bytes_value_next_to_an_array_is_still_refused_as_a_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bytes-and-array.avro");
    let mut payload = zigzag(1);
    payload.extend(zigzag(2));
    payload.extend(zigzag(0));
    append_avro_bytes(&mut payload, &vec![b'x'; 70_000_000]);
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"R","fields":[{"name":"a","type":{"type":"array","items":"int"}},{"name":"b","type":"bytes"}]}"#,
        1,
        &payload,
    );
    assert_value_refusal(&path);
}

fn small_row_then_huge_row_payload() -> Vec<u8> {
    let mut payload = text_rows_payload(1, 1);
    payload.extend(text_rows_payload(1, 70 * 1024 * 1024));
    payload
}

#[test]
fn a_huge_value_sharing_a_null_codec_block_with_a_small_row_is_refused_as_a_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge-null.avro");
    write_raw_ocf(
        &path,
        TEXT_ROW_SCHEMA,
        2,
        &small_row_then_huge_row_payload(),
    );
    assert_value_refusal(&path);
}

#[test]
fn a_huge_value_sharing_a_deflate_block_with_a_small_row_is_refused_as_a_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge-deflate.avro");
    let payload = deflated(&small_row_then_huge_row_payload());
    write_raw_ocf_with_codec(&path, "deflate", TEXT_ROW_SCHEMA, 2, &payload);
    assert_value_refusal(&path);
}
