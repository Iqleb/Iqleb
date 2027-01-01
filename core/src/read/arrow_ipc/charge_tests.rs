use crate::test_support::Xorshift;
use arrow::array::{ArrayRef, DictionaryArray, Int32Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Int32Type, Schema};
use arrow::ipc::writer::FileWriter;
use std::path::Path;
use std::sync::Arc;

use super::accumulate::{Accumulated, OpenError};
use crate::read::guard::Budget;

fn dictionary_columns_file(columns: usize, entries: usize) -> Vec<u8> {
    let mut seed = Xorshift(7);
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let fields: Vec<Field> = (0..columns)
        .map(|c| Field::new(format!("c{c}"), kind.clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let arrays: Vec<ArrayRef> = (0..columns)
        .map(|_| {
            let values: ArrayRef = Arc::new(StringArray::from_iter_values(
                (0..entries).map(|_| format!("v{}", seed.next() % 100_000)),
            ));
            let keys = Int32Array::from(vec![0]);
            Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values).unwrap()) as ArrayRef
        })
        .collect();
    let record = RecordBatch::try_new(schema.clone(), arrays).unwrap();
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &schema).unwrap();
    writer.write(&record).unwrap();
    writer.finish().unwrap();
    drop(writer);
    out
}

fn opened(bytes: &[u8], limit: u64) -> Result<(Option<(Accumulated, u64)>, Budget), OpenError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("charged.arrow");
    std::fs::write(&path, bytes).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    let budget = Budget::new(Path::new("charged.arrow"), limit);
    Accumulated::open_counted(&file, &budget).map(|opened| (opened, budget))
}

fn walk_steps(columns: usize) -> u64 {
    let (opened, _) = opened(&dictionary_columns_file(columns, 1), u64::MAX)
        .ok()
        .unwrap();
    opened.unwrap().1
}

#[test]
fn schema_walk_steps_grow_linearly_with_the_dictionary_count() {
    let at_n = walk_steps(40);
    let at_8n = walk_steps(320);
    assert!(at_8n <= 9 * at_n, "{at_n} then {at_8n}");
}

#[test]
fn dictionary_pieces_are_charged_and_a_small_budget_refuses() {
    let bytes = dictionary_columns_file(4, 20_000);
    let refused = opened(&bytes, 64 * 1024);
    assert!(matches!(refused, Err(OpenError::Refused(_))));
    let (kept, budget) = opened(&bytes, u64::MAX).ok().unwrap();
    assert!(budget.used() >= 4 * 20_000);
    drop(kept);
    assert_eq!(budget.used(), 0);
}

fn used_after_open(entries: usize) -> u64 {
    let (kept, budget) = opened(&dictionary_columns_file(2, entries), u64::MAX)
        .ok()
        .unwrap();
    let used = budget.used();
    drop(kept);
    used
}

#[test]
fn the_dictionary_charge_scales_with_the_entry_count() {
    let at_n = used_after_open(20_000);
    let at_8n = used_after_open(160_000);
    assert!(
        at_8n >= 7 * at_n && at_8n <= 9 * at_n,
        "{at_n} then {at_8n}"
    );
}

fn many_batches_file(batches: usize) -> Vec<u8> {
    let batch =
        RecordBatch::try_from_iter(vec![("v", Arc::new(Int32Array::from(vec![1])) as ArrayRef)])
            .unwrap();
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &batch.schema()).unwrap();
    for _ in 0..batches {
        writer.write(&batch).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out
}

fn preflight_held(bytes: &[u8], limit: u64) -> (Result<(), crate::IqlebError>, u64) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("schema.arrow");
    std::fs::write(&path, bytes).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    let budget = Budget::new(&path, limit);
    let outcome = super::footer::preflight(&path, &file, &budget).map(|_| ());
    (outcome, budget.used())
}

#[test]
fn the_footer_block_list_is_charged_to_the_budget() {
    let bytes = many_batches_file(2_000);
    assert!(preflight_held(&bytes, 16_000).0.is_err());
    assert!(preflight_held(&bytes, u64::MAX).0.is_ok());
}

fn columns_file(columns: usize) -> Vec<u8> {
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let fields: Vec<Field> = (0..columns)
        .map(|c| Field::new(format!("c{c}"), kind.clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &schema).unwrap();
    writer.finish().unwrap();
    drop(writer);
    out
}

fn footer_nodes(bytes: &[u8]) -> u64 {
    let footer = arrow::ipc::root_as_footer(super::tests::footer_bytes(bytes)).unwrap();
    super::footer::schema_nodes(footer.schema().unwrap().fields().into_iter().flatten())
}

#[test]
fn schema_node_steps_grow_linearly_with_the_column_count() {
    let at_n = footer_nodes(&columns_file(40));
    let at_8n = footer_nodes(&columns_file(320));
    assert!(at_8n <= 9 * at_n, "{at_n} then {at_8n}");
}

#[test]
fn the_schema_charge_is_held_and_a_small_budget_refuses() {
    let bytes = columns_file(2_000);
    assert!(preflight_held(&bytes, 16_000).0.is_err());
    let (outcome, used) = preflight_held(&bytes, u64::MAX);
    assert!(outcome.is_ok());
    assert!(used > 0);
}

#[test]
fn the_schema_charge_scales_with_the_column_count() {
    let at_n = preflight_held(&columns_file(1_000), u64::MAX).1;
    assert!(at_n > 0);
    let at_8n = preflight_held(&columns_file(8_000), u64::MAX).1;
    assert!(
        at_8n >= 7 * at_n && at_8n <= 9 * at_n,
        "{at_n} then {at_8n}"
    );
}
