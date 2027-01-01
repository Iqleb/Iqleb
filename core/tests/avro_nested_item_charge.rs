use super::avro_declared_counts::{convert_jsonl, in_child_with_budget, nested_schema};
use super::avro_support::{append_avro_long, write_raw_ocf};
use std::path::Path;

fn seeded_booleans(seed: u64, count: u64) -> impl Iterator<Item = u8> {
    let mut state = seed;
    (0..count).map(move |_| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 63) as u8
    })
}

fn nested_boolean_payload(seed: u64, outer: u64, inner: u64) -> Vec<u8> {
    let mut row = Vec::new();
    append_avro_long(&mut row, outer);
    let mut items = seeded_booleans(seed, outer * inner);
    for _ in 0..outer {
        append_avro_long(&mut row, inner);
        row.extend(items.by_ref().take(inner as usize));
        append_avro_long(&mut row, 0);
    }
    append_avro_long(&mut row, 0);
    row
}

fn assert_refused(path: &Path, label: &str) {
    let error = convert_jsonl(path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{label}: {error}");
    assert!(
        error
            .to_string()
            .contains("Avro nested arrays and maps of items of one byte"),
        "{label}: {error}"
    );
}

#[test]
fn nested_arrays_of_one_byte_items_are_refused_under_a_lowered_budget() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested-booleans.avro");
    write_raw_ocf(
        &path,
        &nested_schema(r#""boolean""#),
        1,
        &nested_boolean_payload(7, 1500, 1000),
    );
    assert_refused(&path, "lowered budget");
}

#[test]
fn small_nested_arrays_of_one_byte_items_convert_under_the_same_budget() {
    if !in_child_with_budget(128) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("small-nested-booleans.avro");
    write_raw_ocf(
        &path,
        &nested_schema(r#""boolean""#),
        1,
        &nested_boolean_payload(7, 10, 10),
    );
    assert_eq!(convert_jsonl(&path).unwrap().lines().count(), 1);
}
