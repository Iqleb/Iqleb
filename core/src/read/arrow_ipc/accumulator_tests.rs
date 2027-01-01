use arrow::array::{ArrayRef, StringArray};
use std::sync::Arc;

use super::accumulate::Accumulated;
use super::tests::{delta_options, dictionary_chain};
use crate::read::guard::Budget;

fn seeded_file(columns: usize, messages: usize, per_message: usize) -> Vec<u8> {
    let all: ArrayRef = Arc::new(StringArray::from_iter_values(
        (0..messages * per_message).map(|i| format!("v{i}")),
    ));
    let last = |entries| entries - 1;
    dictionary_chain(&all, per_message, columns, last, delta_options())
}

fn counted_work(columns: usize, messages: usize, per_message: usize) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("accumulated.arrow");
    std::fs::write(&path, seeded_file(columns, messages, per_message)).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    Accumulated::open_counted(&file, &Budget::new(&path, u64::MAX))
        .ok()
        .unwrap()
        .unwrap()
        .1
}

#[test]
fn accumulator_work_grows_linearly_with_the_message_count() {
    let at_n = counted_work(1, 40, 64);
    let at_8n = counted_work(1, 320, 64);
    assert!(at_8n <= 9 * at_n, "{at_n} then {at_8n}");
}

#[test]
fn accumulator_work_grows_linearly_across_dictionary_columns() {
    for columns in [2, 4] {
        let at_n = counted_work(columns, 40, 16);
        let at_8n = counted_work(columns, 320, 16);
        assert!(at_8n <= 9 * at_n, "{columns}: {at_n} then {at_8n}");
    }
}
