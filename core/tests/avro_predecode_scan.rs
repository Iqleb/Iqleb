use super::avro_declared_counts::{in_child_with_budget, nested_schema, row_schema};
use super::avro_support::{append_avro_bytes, append_avro_long};
use apache_avro::types::Value;
use std::path::Path;

const ENTRY_BYTES: u64 = size_of::<(String, Value)>() as u64;
const VALUE_BYTES: u64 = size_of::<Value>() as u64;
const ONE_MIB_LIMIT: u64 = 512 * 1024;
const SYNC_MARKER: [u8; 16] = [0xa5; 16];

fn over_limit_items(limit: u64) -> u64 {
    limit / VALUE_BYTES + 50_000
}

fn write_ocf_blocks(path: &Path, codec: Option<&str>, schema: &str, blocks: &[(u64, &[u8])]) {
    let mut bytes = b"Obj\x01".to_vec();
    append_avro_long(&mut bytes, if codec.is_some() { 2 } else { 1 });
    append_avro_bytes(&mut bytes, b"avro.schema");
    append_avro_bytes(&mut bytes, schema.as_bytes());
    if let Some(codec) = codec {
        append_avro_bytes(&mut bytes, b"avro.codec");
        append_avro_bytes(&mut bytes, codec.as_bytes());
    }
    append_avro_long(&mut bytes, 0);
    bytes.extend(SYNC_MARKER);
    for &(count, payload) in blocks {
        append_avro_long(&mut bytes, count);
        append_avro_long(&mut bytes, payload.len() as u64);
        bytes.extend(payload);
        bytes.extend(SYNC_MARKER);
    }
    std::fs::write(path, bytes).unwrap();
}

fn write_ocf_with_trailing_header(
    path: &Path,
    schema: &str,
    first: (u64, &[u8]),
    trailing_count: u64,
    trailing_size: u64,
) {
    let mut bytes = b"Obj\x01".to_vec();
    append_avro_long(&mut bytes, 2);
    append_avro_bytes(&mut bytes, b"avro.schema");
    append_avro_bytes(&mut bytes, schema.as_bytes());
    append_avro_bytes(&mut bytes, b"avro.codec");
    append_avro_bytes(&mut bytes, b"null");
    append_avro_long(&mut bytes, 0);
    bytes.extend(SYNC_MARKER);
    append_avro_long(&mut bytes, first.0);
    append_avro_long(&mut bytes, first.1.len() as u64);
    bytes.extend(first.1);
    bytes.extend(SYNC_MARKER);
    append_avro_long(&mut bytes, trailing_count);
    append_avro_long(&mut bytes, trailing_size);
    std::fs::write(path, bytes).unwrap();
}

fn pad_to(mut bytes: Vec<u8>, target_len: usize) -> Vec<u8> {
    assert!(
        bytes.len() <= target_len,
        "payload length {} exceeds target {target_len}",
        bytes.len()
    );
    bytes.resize(target_len, 0);
    bytes
}

fn nested_array_payload(inner_items: u64, target_len: usize) -> Vec<u8> {
    let mut payload = Vec::new();
    append_avro_long(&mut payload, 1);
    append_avro_long(&mut payload, inner_items);
    pad_to(payload, target_len)
}

fn flat_items_payload(items: u64, target_len: usize) -> Vec<u8> {
    let mut payload = Vec::new();
    append_avro_long(&mut payload, items);
    pad_to(payload, target_len)
}

fn nested_map_payload(inner_items: u64, target_len: usize) -> Vec<u8> {
    let mut payload = Vec::new();
    append_avro_long(&mut payload, 1);
    append_avro_long(&mut payload, 0);
    append_avro_long(&mut payload, inner_items);
    pad_to(payload, target_len)
}

fn assert_walked_one_byte(path: &Path, label: &str) {
    let error = iqleb_core::inspect(path, None).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{label}: {error}");
    assert!(
        error
            .to_string()
            .contains("Avro nested arrays and maps of items of one byte"),
        "{label}: {error}"
    );
}

fn assert_skipped_walk(path: &Path, label: &str) {
    let error = iqleb_core::inspect(path, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{label}: {error}");
}

fn assert_walked(schema: &str, blocks: &[(u64, &[u8])], label: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("walked.avro");
    write_ocf_blocks(&path, Some("null"), schema, blocks);
    assert_walked_one_byte(&path, label);
}

fn assert_skipped(schema: &str, blocks: &[(u64, &[u8])], label: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("skipped.avro");
    write_ocf_blocks(&path, Some("null"), schema, blocks);
    assert_skipped_walk(&path, label);
}

fn ref_record_chain_fields(count: usize, leaf: &str) -> Vec<String> {
    let mut fields = Vec::with_capacity(count);
    fields.push(format!(
        r#"{{"name":"d0","type":{{"type":"record","name":"R0","fields":[{{"name":"x","type":{leaf}}}]}}}}"#
    ));
    for level in 1..count {
        fields.push(format!(
            r#"{{"name":"d{level}","type":{{"type":"record","name":"R{level}","fields":[{{"name":"x","type":"R{}"}}]}}}}"#,
            level - 1
        ));
    }
    fields
}

fn inline_record_chain(levels: usize, leaf: &str) -> String {
    let mut schema = leaf.to_string();
    for level in 0..levels {
        schema = format!(
            r#"{{"type":"record","name":"I{level}","fields":[{{"name":"x","type":{schema}}}]}}"#
        );
    }
    schema
}

#[test]
fn item_sizes_and_record_exclusion_gate_the_scan() {
    if !in_child_with_budget(1) {
        return;
    }
    let items = over_limit_items(ONE_MIB_LIMIT);
    let payload = nested_array_payload(items, 8192);

    for (name, inner) in [
        ("float", r#""float""#),
        ("double", r#""double""#),
        (
            "duration",
            r#"{"type":"fixed","name":"Dur","size":12,"logicalType":"duration"}"#,
        ),
        ("fixed-two", r#"{"type":"fixed","name":"Two","size":2}"#),
    ] {
        assert_skipped(&nested_schema(inner), &[(1, &payload)], name);
    }

    let ref_record_schema = row_schema(
        r#"{"name":"d","type":{"type":"record","name":"OneByte","fields":[{"name":"b","type":"boolean"}]}},{"name":"v","type":{"type":"array","items":{"type":"array","items":"OneByte"}}}"#,
    );
    let mut prefixed = vec![0u8];
    prefixed.extend(nested_array_payload(items, 8191));
    assert_skipped(
        &ref_record_schema,
        &[(1, &prefixed)],
        "named one-byte record",
    );

    for (name, inner) in [
        ("boolean", r#""boolean""#),
        ("union-null-float", r#"["null","float"]"#),
        (
            "union-nested-null-record",
            r#"[{"type":"record","name":"A","fields":[{"name":"f","type":{"type":"record","name":"B","fields":[{"name":"x","type":"null"}]}}]},"float"]"#,
        ),
    ] {
        assert_walked(&nested_schema(inner), &[(1, &payload)], name);
    }

    let ref_fixed_schema = row_schema(
        r#"{"name":"d","type":{"type":"fixed","name":"F1","size":1}},{"name":"v","type":{"type":"array","items":{"type":"array","items":"F1"}}}"#,
    );
    assert_walked(&ref_fixed_schema, &[(1, &prefixed)], "named one-byte fixed");
}

#[test]
fn min_bytes_depth_increment_counts_records_and_refs_by_one() {
    if !in_child_with_budget(1) {
        return;
    }
    let payload = nested_array_payload(over_limit_items(ONE_MIB_LIMIT), 8192);

    let inline_union = format!(r#"[{},"float"]"#, inline_record_chain(16, r#""null""#));
    assert_walked(
        &nested_schema(&inline_union),
        &[(1, &payload)],
        "16 inline records",
    );

    let mut fields = ref_record_chain_fields(11, r#""null""#);
    fields.push(
        r#"{"name":"v","type":{"type":"array","items":{"type":"array","items":["R10","float"]}}}"#
            .to_string(),
    );
    assert_walked(
        &row_schema(&fields.join(",")),
        &[(1, &payload)],
        "11 ref-record pairs",
    );
}

#[test]
fn nesting_and_map_structure_gate_the_scan() {
    if !in_child_with_budget(1) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let items = over_limit_items(ONE_MIB_LIMIT);

    assert_skipped(
        &row_schema(r#"{"name":"v","type":{"type":"array","items":"boolean"}}"#),
        &[(1, &flat_items_payload(items, 8192))],
        "flat array",
    );

    assert_skipped(
        &row_schema(r#"{"name":"v","type":{"type":"map","values":"boolean"}}"#),
        &[(1, &flat_items_payload(items, 8192))],
        "flat map",
    );

    assert_walked(
        &row_schema(
            r#"{"name":"v","type":{"type":"map","values":{"type":"map","values":"boolean"}}}"#,
        ),
        &[(1, &nested_map_payload(items, 8192))],
        "nested map",
    );

    let zero_size_path = dir.path().join("zero-size.avro");
    write_ocf_blocks(
        &zero_size_path,
        Some("null"),
        &nested_schema(r#""null""#),
        &[(1, &nested_array_payload(items, 16))],
    );
    let error = iqleb_core::inspect(&zero_size_path, None).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "zero size: {error}");
    assert!(
        error
            .to_string()
            .contains("Avro arrays and maps of items with no bytes"),
        "zero size: {error}"
    );
}

#[test]
fn depth_guards_and_saturating_charge_additions_force_the_walk() {
    if !in_child_with_budget(1) {
        return;
    }
    let items = over_limit_items(ONE_MIB_LIMIT);

    let mut nest_fields =
        vec![r#"{"name":"a","type":{"type":"array","items":"boolean"}}"#.to_string()];
    nest_fields.extend(ref_record_chain_fields(15, r#""float""#));
    nest_fields.push(
        r#"{"name":"deep","type":{"type":"record","name":"Wrap","fields":[{"name":"f","type":"R14"}]}}"#
            .to_string(),
    );
    assert_walked(
        &row_schema(&nest_fields.join(",")),
        &[(1, &flat_items_payload(items, 8192))],
        "nests_small_items depth 32",
    );

    let mut charge_fields = vec![
        r#"{"name":"v","type":{"type":"array","items":{"type":"array","items":"boolean"}}}"#
            .to_string(),
    ];
    charge_fields.extend(ref_record_chain_fields(15, r#""float""#));
    charge_fields.push(
        r#"{"name":"deep","type":{"type":"record","name":"Wrap","fields":[{"name":"f","type":"R14"}]}}"#
            .to_string(),
    );
    assert_walked(
        &row_schema(&charge_fields.join(",")),
        &[(1, &nested_array_payload(items, 16))],
        "charge_per_byte depth 32",
    );

    let mut union_fields = vec![
        r#"{"name":"v","type":{"type":"array","items":{"type":"array","items":"boolean"}}}"#
            .to_string(),
    ];
    union_fields.extend(ref_record_chain_fields(15, r#""float""#));
    union_fields.push(
        r#"{"name":"u","type":[{"type":"record","name":"BranchA","fields":[{"name":"x","type":"float"}]},{"type":"record","name":"WrapUnion","fields":[{"name":"f","type":"R14"}]}]}"#
            .to_string(),
    );
    assert_walked(
        &row_schema(&union_fields.join(",")),
        &[(1, &nested_array_payload(items, 16))],
        "charge_per_byte union saturating",
    );
}

#[test]
fn charge_per_byte_counts_field_names_arrays_and_maps() {
    if !in_child_with_budget(1) {
        return;
    }
    let items = over_limit_items(ONE_MIB_LIMIT);

    let name_len = 30usize;
    let field_name = "a".repeat(name_len);
    let name_schema = row_schema(&format!(
        r#"{{"name":"{field_name}","type":{{"type":"array","items":{{"type":"array","items":"boolean"}}}}}}"#
    ));
    let name_factor = 2 * ENTRY_BYTES + name_len as u64;
    let name_bytes = (ONE_MIB_LIMIT / name_factor + 1) as usize;
    assert!((name_bytes as u64) * (2 * ENTRY_BYTES - name_len as u64) <= ONE_MIB_LIMIT);
    assert_walked(
        &name_schema,
        &[(1, &nested_array_payload(items, name_bytes))],
        "field name length",
    );

    let inner_name = "b".repeat(200);
    let inner_record = format!(
        r#"{{"type":"record","name":"Inner","fields":[{{"name":"{inner_name}","type":{{"type":"array","items":{{"type":"array","items":"boolean"}}}}}}]}}"#
    );
    let container_factor = 3 * ENTRY_BYTES + 201;
    let container_bytes = (ONE_MIB_LIMIT / container_factor + 1) as usize;
    assert!((container_bytes as u64) * (2 * ENTRY_BYTES + 1) <= ONE_MIB_LIMIT);

    let array_schema = row_schema(&format!(
        r#"{{"name":"v","type":{{"type":"array","items":{inner_record}}}}}"#
    ));
    let mut array_payload = Vec::new();
    append_avro_long(&mut array_payload, 1);
    append_avro_long(&mut array_payload, 1);
    append_avro_long(&mut array_payload, items);
    assert_walked(
        &array_schema,
        &[(1, &pad_to(array_payload, container_bytes))],
        "charge_per_byte array",
    );

    let map_schema = row_schema(&format!(
        r#"{{"name":"v","type":{{"type":"map","values":{inner_record}}}}}"#
    ));
    let mut map_payload = Vec::new();
    append_avro_long(&mut map_payload, 1);
    append_avro_long(&mut map_payload, 0);
    append_avro_long(&mut map_payload, 1);
    append_avro_long(&mut map_payload, items);
    assert_walked(
        &map_schema,
        &[(1, &pad_to(map_payload, container_bytes))],
        "charge_per_byte map",
    );
}

#[test]
fn header_bound_codecs_exact_threshold_and_batch_boundaries() {
    if !in_child_with_budget(1) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let items = over_limit_items(ONE_MIB_LIMIT);

    let target_factor = 256u64;
    let pad_name_len = (target_factor - 2 * ENTRY_BYTES) as usize;
    let schema = row_schema(&format!(
        r#"{{"name":"{}","type":{{"type":"array","items":{{"type":"array","items":"boolean"}}}}}}"#,
        "c".repeat(pad_name_len)
    ));
    let threshold = (ONE_MIB_LIMIT / target_factor) as usize;
    assert_eq!(threshold as u64 * target_factor, ONE_MIB_LIMIT);

    let at_payload = nested_array_payload(items, threshold);
    assert_skipped(
        &schema,
        &[(1, &at_payload)],
        "null codec at exact threshold",
    );

    let empty_codec_path = dir.path().join("empty-codec-at.avro");
    write_ocf_blocks(&empty_codec_path, None, &schema, &[(1, &at_payload)]);
    assert_skipped_walk(&empty_codec_path, "empty codec at exact threshold");

    let above_payload = nested_array_payload(items, threshold + 1);
    assert_walked(&schema, &[(1, &above_payload)], "one byte above threshold");

    assert_skipped(
        &schema,
        &[(0, &[]), (1, &at_payload)],
        "leading zero-record block",
    );

    let two_block_size = threshold * 2 / 3;
    let two_first = nested_array_payload(items, two_block_size);
    let two_second = vec![0u8; two_block_size];
    assert_walked(
        &schema,
        &[(1, &two_first), (1, &two_second)],
        "two blocks in same batch",
    );

    let three_block_size = threshold / 3 + 16;
    assert!(three_block_size * 2 <= threshold && three_block_size * 3 > threshold);
    let three_first = nested_array_payload(items, three_block_size);
    let three_pad = vec![0u8; three_block_size];
    assert_walked(
        &schema,
        &[(1, &three_first), (1, &three_pad), (1, &three_pad)],
        "three blocks in same batch",
    );

    assert_walked(
        &schema,
        &[(8192, &above_payload), (1, &[0u8; 16])],
        "heavy first batch then small second",
    );

    let span_first = nested_array_payload(items, 16);
    let span_block = vec![0u8; two_block_size];
    assert_walked(
        &schema,
        &[(1, &span_first), (8192, &span_block), (1, &span_block)],
        "block spanning batch boundary",
    );
}

#[test]
fn header_bound_multiplication_saturates_instead_of_wrapping() {
    if !in_child_with_budget(64) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let limit = 32u64 * 1024 * 1024;

    let mut r0_fields = Vec::new();
    let mut r0_names = 0u64;
    for index in 0..16usize {
        let name = format!("f{index:02}_{}", "x".repeat(3800));
        r0_names += name.len() as u64;
        r0_fields.push(format!(r#"{{"name":"{name}","type":"boolean"}}"#));
    }
    let r0_charge = 16 * ENTRY_BYTES + r0_names;

    let mut r1_fields = Vec::new();
    let mut r1_names = 0u64;
    for index in 0..20usize {
        let name = format!("g{index:02}");
        r1_names += name.len() as u64;
        r1_fields.push(format!(r#"{{"name":"{name}","type":"R0"}}"#));
    }
    let r1_charge = 20 * ENTRY_BYTES + r1_names + 20 * r0_charge;

    let mut r2_fields = Vec::new();
    let mut r2_names = 0u64;
    for index in 0..24usize {
        let name = format!("h{index:02}");
        r2_names += name.len() as u64;
        r2_fields.push(format!(r#"{{"name":"{name}","type":"R1"}}"#));
    }
    let r2_charge = 24 * ENTRY_BYTES + r2_names + 24 * r1_charge;

    let schema = row_schema(&format!(
        r#"{{"name":"v","type":{{"type":"array","items":{{"type":"array","items":"boolean"}}}}}},{{"name":"d0","type":{{"type":"record","name":"R0","fields":[{}]}}}},{{"name":"d1","type":{{"type":"record","name":"R1","fields":[{}]}}}},{{"name":"d2","type":{{"type":"record","name":"R2","fields":[{}]}}}}"#,
        r0_fields.join(","),
        r1_fields.join(","),
        r2_fields.join(",")
    ));
    let factor = 4 * ENTRY_BYTES + 7 + r0_charge + r1_charge + r2_charge + ENTRY_BYTES;
    assert!(
        factor < limit,
        "factor {factor} must stay below limit {limit}"
    );

    let wrap_bytes = ((1u128 << 64) / u128::from(factor) + 1) as u64;
    assert!(wrap_bytes.wrapping_mul(factor) <= limit);
    assert_eq!(wrap_bytes.saturating_mul(factor), u64::MAX);

    let first_payload = nested_array_payload(over_limit_items(limit), 16);
    let path = dir.path().join("wrap-mul.avro");
    write_ocf_with_trailing_header(&path, &schema, (1, &first_payload), 1, wrap_bytes - 16);
    assert_walked_one_byte(&path, "saturating_mul overflow");
}

#[test]
fn header_bound_caps_ceiling_at_max_declared_elements() {
    if !in_child_with_budget(32_768) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut wide_fields = vec![r#"{"name":"b","type":"boolean"}"#.to_string()];
    for index in 0..999usize {
        wide_fields.push(format!(r#"{{"name":"a{index}","type":"null"}}"#));
    }
    let schema = row_schema(&format!(
        r#"{{"name":"v","type":{{"type":"array","items":{{"type":"array","items":"boolean"}}}}}},{{"name":"w","type":{{"type":"array","items":{{"type":"record","name":"Wide","fields":[{}]}}}}}}"#,
        wide_fields.join(",")
    ));
    let mut row = Vec::new();
    append_avro_long(&mut row, 0);
    append_avro_long(&mut row, 9);
    row.extend([0u8; 9]);
    append_avro_long(&mut row, 0);
    let payload: Vec<u8> = std::iter::repeat_n(row, 8192).flatten().collect();

    let path = dir.path().join("cap-ceiling.avro");
    write_ocf_blocks(&path, Some("null"), &schema, &[(8192, &payload)]);
    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "cap ceiling: {error}");
    assert!(
        error.to_string().contains("more than Iqleb reads at once"),
        "cap ceiling: {error}"
    );
}
