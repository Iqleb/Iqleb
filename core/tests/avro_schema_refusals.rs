use super::avro_support::{append_avro_long, record, write_avro, write_raw_ocf};
use crate::common::cut_file::tag;
use crate::common::options::options_for;
use apache_avro::types::Value;
use apache_avro::{Codec, DeflateSettings};
use iqleb_core::OutputFormat;
use std::path::Path;

#[test]
fn hostile_fixed_and_decimal_schema_sizes_are_rejected_before_rows_decode() {
    let dir = tempfile::tempdir().unwrap();
    let fixed = dir.path().join("huge-fixed.avro");
    write_raw_ocf(
        &fixed,
        r#"{"type":"record","name":"HugeFixed","fields":[{"name":"value","type":{"type":"fixed","name":"Huge","size":67108865}}]}"#,
        0,
        &[],
    );
    let decimal = dir.path().join("huge-decimal.avro");
    write_raw_ocf(
        &decimal,
        r#"{"type":"record","name":"HugeDecimal","fields":[{"name":"value","type":{"type":"bytes","logicalType":"decimal","precision":67108865,"scale":67108864}}]}"#,
        0,
        &[],
    );

    for path in [fixed, decimal] {
        let error = iqleb_core::inspect(&path, None).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{error}");
        assert!(error.to_string().contains("limit"), "{error}");
    }
}

#[test]
fn strict_union_validation_bounds_zero_byte_collection_counts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge-null-array.avro");
    let mut payload = vec![0];
    append_avro_long(&mut payload, 3_000_000);
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"NullArray","fields":[{"name":"note","type":["null","string"]},{"name":"items","type":{"type":"array","items":"null"}}]}"#,
        1,
        &payload,
    );

    let outcome = std::panic::catch_unwind(|| iqleb_core::inspect(&path, None));
    assert!(outcome.is_ok(), "forged collection count must not panic");
    let error = outcome.unwrap().unwrap_err();
    assert_eq!(error.kind(), "read-failed", "{error}");
    assert!(
        error.to_string().contains("strict validation limit"),
        "{error}"
    );
}

#[test]
fn strict_union_validation_uses_the_file_expansion_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("compressed-null-expansion.avro");
    let schema = r#"{"type":"record","name":"CompressedNulls","fields":[{"name":"note","type":["null","string"]}]}"#;
    write_avro(
        &path,
        schema,
        (0..270_000).map(|_| record([("note", Value::Union(0, Box::new(Value::Null)))])),
        Codec::Deflate(DeflateSettings::default()),
    );

    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(tag(&error), "avro-refused", "{error}");
    assert!(
        error
            .to_string()
            .contains("strict Avro validation exceeds the"),
        "{error}"
    );
    assert!(error.to_string().contains("expansion limit"), "{error}");
}

#[test]
fn strict_union_validation_applies_the_record_floor_only_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bounded-null-expansion.avro");
    let schema = r#"{"type":"record","name":"BoundedNulls","fields":[{"name":"note","type":["null","string"]}]}"#;
    write_avro(
        &path,
        schema,
        (0..140_000).map(|_| record([("note", Value::Union(0, Box::new(Value::Null)))])),
        Codec::Deflate(DeflateSettings::default()),
    );

    let info = iqleb_core::inspect(&path, None)
        .expect("a valid file below the normal row-expansion limit should read");
    assert_eq!(info.sample.len(), 10);
}

#[test]
fn a_zero_byte_object_count_cannot_expand_without_bound() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reuse-count.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"EmptyValues","fields":[{"name":"nothing","type":"null"}]}"#,
        270_000,
        &[],
    );
    let output = dir.path().join("reuse-count.jsonl");
    let options = options_for(OutputFormat::Jsonl);

    let error = iqleb_core::convert(&path, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(tag(&error), "avro-refused", "{error}");
    assert!(
        error.to_string().contains("decoded Avro values exceed the"),
        "{error}"
    );
    assert!(error.to_string().contains("expansion limit"), "{error}");
}

#[test]
fn a_recursive_general_union_schema_is_rejected_without_unbounded_recursion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recursive-general-union.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"Node","fields":[{"name":"next","type":["null","string","Node"]}]}"#,
        0,
        &[],
    );

    let outcome = std::panic::catch_unwind(|| iqleb_core::inspect(&path, None));
    assert!(
        outcome.is_ok(),
        "recursive schema validation must not panic"
    );
    let error = outcome.unwrap().unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(error.to_string().contains("refers to itself"), "{error}");
    assert!(!error.to_string().contains("crafted"), "{error}");
}

const LONG_LIST_SCHEMA: &str = r#"{"type":"record","name":"LongList","fields":[{"name":"value","type":"long"},{"name":"next","type":["null","LongList"]}]}"#;

fn write_long_list(path: &Path) {
    write_raw_ocf(path, LONG_LIST_SCHEMA, 2, &[2, 2, 4, 0, 6, 0]);
}

#[test]
fn the_spec_long_list_schema_is_refused_as_recursive_by_convert_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("longlist.avro");
    write_long_list(&path);
    let output = dir.path().join("longlist.jsonl");
    let options = options_for(OutputFormat::Jsonl);

    let error = iqleb_core::convert(&path, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().contains("'LongList' refers to itself"),
        "{error}"
    );
    assert!(!error.to_string().contains("crafted"), "{error}");
    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().contains("'LongList' refers to itself"),
        "{error}"
    );
}

#[test]
fn mutually_recursive_record_schemas_are_refused_as_recursive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mutual.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"A","fields":[{"name":"b","type":["null",{"type":"record","name":"B","fields":[{"name":"a","type":["null","A"]}]}]}]}"#,
        0,
        &[],
    );

    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().contains("'A' refers to itself"),
        "{error}"
    );
}

#[test]
fn a_named_record_reused_in_sibling_fields_still_plans() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.avro");
    let schema = r#"{"type":"record","name":"Trip","fields":[{"name":"from","type":{"type":"record","name":"Point","fields":[{"name":"x","type":"long"}]}},{"name":"to","type":"Point"}]}"#;
    write_avro(
        &path,
        schema,
        [record([
            ("from", record([("x", Value::Long(1))])),
            ("to", record([("x", Value::Long(2))])),
        ])],
        Codec::Null,
    );

    let info = iqleb_core::inspect(&path, None).expect("a shared named record is not recursive");
    assert_eq!(info.sample.len(), 1);
}
