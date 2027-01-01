use std::path::Path;

use super::{open, open_unguarded, MAX_HELD_BYTES, RECORDS_STAGE};
use crate::cancel::ConversionCancellation;
use crate::format::InputFormat;
use crate::read::guard::Budget;
use crate::read::json::tree::{record_bytes, Json};
use crate::read::text_parallel;
use crate::read::SchemaScope;

const ITEMS: usize = 2_000;

fn seeded_msgpack(records: usize) -> Vec<u8> {
    let mut record = vec![0x81, 0xa1, b'a', 0xdc];
    record.extend((ITEMS as u16).to_be_bytes());
    record.extend(std::iter::repeat_n(0x01, ITEMS));
    record.repeat(records)
}

fn rows_of_each_batch(path: &Path) -> Vec<usize> {
    open(
        path,
        InputFormat::Msgpack,
        &[],
        SchemaScope::Sample,
        &ConversionCancellation::new(),
    )
    .unwrap()
    .batches
    .map(|batch| batch.unwrap().num_rows())
    .collect()
}

#[test]
fn a_batch_closes_once_its_records_hold_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("records.msgpack");
    let each = record_bytes(&vec![("a".into(), Json::Array(vec![Json::Null; ITEMS]))]);
    let most = (MAX_HELD_BYTES / each + 1) as usize;
    for records in [50, 400] {
        std::fs::write(&path, seeded_msgpack(records)).unwrap();
        let rows = rows_of_each_batch(&path);
        assert_eq!(rows.iter().sum::<usize>(), records);
        assert!(rows.iter().all(|rows| *rows <= most), "{most}: {rows:?}");
    }
}

#[test]
fn records_past_the_budget_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("records.msgpack");
    std::fs::write(&path, seeded_msgpack(2)).unwrap();
    for limit in [1, 10_000] {
        let mut source = open_unguarded(
            &path,
            InputFormat::Msgpack,
            &[],
            SchemaScope::Sample,
            &ConversionCancellation::new(),
            &text_parallel::stamp(&path).unwrap(),
            Budget::new(&path, limit),
        )
        .unwrap();
        let error = source.batches.next().unwrap().unwrap_err();
        assert!(error.to_string().contains(RECORDS_STAGE), "{error}");
    }
}

#[test]
fn a_record_is_charged_in_step_with_the_values_it_holds() {
    let bytes = |items: usize| {
        record_bytes(&vec![(
            "a".into(),
            Json::Array(vec![Json::Str("text".into()); items]),
        )])
    };
    let base = bytes(0);
    assert_eq!(bytes(800) - base, 8 * (bytes(100) - base));
    assert_eq!(bytes(100) - base, (100 * (size_of::<Json>() + 4)) as u64);
}
