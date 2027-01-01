#![cfg(target_os = "linux")]

use super::parquet_wide_schema::{
    assert_converts, assert_refused_naming, outcomes_for, tuned_budget, Outcomes, LEAF_BYTES,
    PLAIN_NAMES,
};
use arrow::array::{ArrayRef, Int64Array};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const BUDGET_MB: u64 = 200;
const NARROW: usize = 64;
const MANY_GROUPS: usize = 16_384;
const WIDE: usize = 4_096;
const TALL: usize = 20_000;
const CHUNK_BYTES: u64 = 1024;
const BATCH_VALUE_BYTES: u64 = 24;
const EDGE_GROUPS: usize = 32;
const EDGE_ROWS: usize = 4_096;

fn parquet_with_chunks_inner(
    dir: &Path,
    columns: usize,
    groups: usize,
    rows_per_group: usize,
) -> PathBuf {
    let fields: Vec<Field> = (0..columns)
        .map(|i| Field::new(format!("{i:0>8}"), DataType::Int64, true))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let path = dir.join(format!(
        "chunks_{columns}_{groups}_{rows_per_group}.parquet"
    ));
    let properties = WriterProperties::builder()
        .set_max_row_group_row_count(Some(rows_per_group))
        .build();
    let mut writer = ArrowWriter::try_new(
        std::fs::File::create(&path).unwrap(),
        schema.clone(),
        Some(properties),
    )
    .unwrap();
    let rows = groups * rows_per_group;
    let column: ArrayRef = Arc::new(Int64Array::from(vec![7; rows]));
    writer
        .write(&RecordBatch::try_new(schema, vec![column; columns]).unwrap())
        .unwrap();
    writer.close().unwrap();
    path
}

fn outcomes(name: &str, columns: usize, groups: usize, rows_per_group: usize) -> Outcomes {
    outcomes_within(name, BUDGET_MB, columns, groups, rows_per_group)
}

fn outcomes_within(
    name: &str,
    budget_mb: u64,
    columns: usize,
    groups: usize,
    rows_per_group: usize,
) -> Outcomes {
    outcomes_for(&format!("parquet_chunk_budget::{name}"), budget_mb, |dir| {
        parquet_with_chunks(dir, columns, groups, rows_per_group)
    })
}

#[test]
fn many_row_groups_of_a_narrow_table_are_refused_for_convert_and_inspect() {
    let result = outcomes(
        "many_row_groups_of_a_narrow_table_are_refused_for_convert_and_inspect",
        NARROW,
        MANY_GROUPS,
        1,
    );
    assert_refused_naming(NARROW, result);
}

#[test]
fn a_wide_tall_table_is_refused_for_convert_and_inspect() {
    let result = outcomes(
        "a_wide_tall_table_is_refused_for_convert_and_inspect",
        WIDE,
        1,
        TALL,
    );
    assert_refused_naming(WIDE, result);
}

#[test]
fn a_table_that_fits_the_budget_converts() {
    let result = outcomes("a_table_that_fits_the_budget_converts", NARROW, 16, 100);
    assert_converts(result);
}

fn chunk_edge(exact_fit: bool) -> (u64, usize) {
    let added_groups = EDGE_GROUPS as u64 - 1;
    tuned_budget(
        LEAF_BYTES + PLAIN_NAMES + (CHUNK_BYTES + BATCH_VALUE_BYTES) * added_groups,
        added_groups,
        exact_fit,
    )
}

fn batch_edge(exact_fit: bool) -> (u64, usize) {
    tuned_budget(
        LEAF_BYTES + PLAIN_NAMES + BATCH_VALUE_BYTES * (EDGE_ROWS as u64 - 1),
        BATCH_VALUE_BYTES,
        exact_fit,
    )
}

#[test]
fn the_last_column_that_fits_with_its_column_chunks_converts() {
    let (budget, fits) = chunk_edge(true);
    let result = outcomes_within(
        "the_last_column_that_fits_with_its_column_chunks_converts",
        budget,
        fits,
        EDGE_GROUPS,
        1,
    );
    assert_converts(result);
}

#[test]
fn one_column_past_the_budget_with_its_column_chunks_is_refused() {
    let (budget, fitting) = chunk_edge(false);
    let over = fitting + 1;
    let result = outcomes_within(
        "one_column_past_the_budget_with_its_column_chunks_is_refused",
        budget,
        over,
        EDGE_GROUPS,
        1,
    );
    assert_refused_naming(over, result);
}

#[test]
fn the_last_column_that_fits_with_its_batch_values_converts() {
    let (budget, fits) = batch_edge(true);
    let result = outcomes_within(
        "the_last_column_that_fits_with_its_batch_values_converts",
        budget,
        fits,
        1,
        EDGE_ROWS,
    );
    assert_converts(result);
}

#[test]
fn one_column_past_the_budget_with_its_batch_values_is_refused() {
    let (budget, fitting) = batch_edge(false);
    let over = fitting + 1;
    let result = outcomes_within(
        "one_column_past_the_budget_with_its_batch_values_is_refused",
        budget,
        over,
        1,
        EDGE_ROWS,
    );
    assert_refused_naming(over, result);
}

fn parquet_with_chunks(dir: &Path, c: usize, g: usize, r: usize) -> PathBuf {
    let d = dir.to_path_buf();
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || parquet_with_chunks_inner(&d, c, g, r))
        .unwrap()
        .join()
        .unwrap()
}
