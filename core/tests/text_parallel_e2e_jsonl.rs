use std::fs;
use std::io::Write as _;
use std::path::Path;

use crate::text_parallel_e2e::support::*;

fn write_flat_jsonl(path: &Path) -> u64 {
    let mut w = fs::File::create(path).unwrap();
    let rows = 4_000u64;
    for i in 0..rows {
        writeln!(
            w,
            "{{\"id\":{i},\"name\":\"item-{i}\",\"score\":{}.5}}",
            i % 100
        )
        .unwrap();
    }
    rows
}

fn write_nested_jsonl(path: &Path) -> u64 {
    let mut w = fs::File::create(path).unwrap();
    let rows = 4_000u64;
    for i in 0..rows {
        writeln!(
            w,
            "{{\"id\":{i},\"tags\":[\"a{i}\",\"b{i}\"],\"note\":\"row-{i}\"}}"
        )
        .unwrap();
    }
    rows
}

#[test]
fn jsonl_flat_parallel_matches_sequential() {
    if is_child() {
        child_convert();
        return;
    }
    if !has_five_logical_cpus_for_jsonl_parquet(
        "text_parallel_e2e_jsonl::jsonl_flat_parallel_matches_sequential",
    ) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("flat.jsonl");
    let rows = write_flat_jsonl(&input);

    assert_parallel_parity(
        "text_parallel_e2e_jsonl::jsonl_flat_parallel_matches_sequential",
        FORCE_PARALLEL_JSONL_PARQUET,
        &[],
        &input,
        "parquet",
        rows,
    );
}

#[test]
fn jsonl_manual_parallel_matches_sequential() {
    if is_child() {
        child_convert();
        return;
    }
    if !has_five_logical_cpus_for_jsonl_parquet(
        "text_parallel_e2e_jsonl::jsonl_manual_parallel_matches_sequential",
    ) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("nested.jsonl");
    let rows = write_nested_jsonl(&input);

    assert_parallel_parity(
        "text_parallel_e2e_jsonl::jsonl_manual_parallel_matches_sequential",
        FORCE_PARALLEL_JSONL_PARQUET,
        &[],
        &input,
        "parquet",
        rows,
    );
}
