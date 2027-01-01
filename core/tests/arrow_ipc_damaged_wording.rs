use crate::common::unqueued::convert;
use arrow::array::{
    ArrayRef, DictionaryArray, Float64Array, Int64Array, ListArray, RecordBatch, StringArray,
    StructArray,
};
use arrow::datatypes::{DataType, Field, Int32Type};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;
use std::sync::Arc;

const LIBRARY_TEXT: [&str; 6] = [
    "Invalid argument error",
    "Offset invariant",
    "out of bounds",
    "Arrow error",
    "External error",
    "Invalid UTF8",
];

fn batch(first: i64) -> RecordBatch {
    let ints = Int64Array::from_iter_values(first..first + 10);
    let strings = StringArray::from_iter_values((first..first + 10).map(|k| format!("s{k}")));
    let floats = Float64Array::from_iter_values((first..first + 10).map(|k| k as f64 / 3.0));
    let nested = StructArray::from(vec![(
        Arc::new(Field::new("x", DataType::Int64, false)),
        Arc::new(Int64Array::from_iter_values(first..first + 10)) as ArrayRef,
    )]);
    let lists = ListArray::from_iter_primitive::<arrow::datatypes::Int32Type, _, _>(
        (0..10).map(|k| Some(vec![Some(k), Some(k + 1)])),
    );
    let dictionary: DictionaryArray<Int32Type> = (0..10)
        .map(|k| ["p", "q", "r"][k % 3])
        .collect::<Vec<_>>()
        .into_iter()
        .collect();
    RecordBatch::try_from_iter(vec![
        ("a", Arc::new(ints) as ArrayRef),
        ("b", Arc::new(strings)),
        ("c", Arc::new(floats)),
        ("d", Arc::new(nested)),
        ("e", Arc::new(lists)),
        ("f", Arc::new(dictionary)),
    ])
    .expect("valid Arrow IPC test batch")
}

fn encode() -> Vec<u8> {
    let batches: Vec<RecordBatch> = (0..4).map(|k| batch(k * 10)).collect();
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &batches[0].schema()).unwrap();
    batches.iter().for_each(|b| writer.write(b).unwrap());
    writer.finish().unwrap();
    out
}

fn assert_in_our_words(error: &IqlebError, mutant: &str) {
    let text = error.to_string();
    let fields = format!("{:?}", error.fields());
    for banned in LIBRARY_TEXT {
        assert!(
            !text.contains(banned) && !fields.contains(banned),
            "{mutant}: {text} {fields}"
        );
    }
    assert!(!fields.contains("\"foreign\""), "{mutant}: {text} {fields}");
    assert!(
        ["invalid-data", "empty-input"].contains(&error.kind())
            || fields.contains("column-text-not-utf8"),
        "{mutant}: {text} {fields}"
    );
}

fn sweep(dir: &Path, name: &str, mutants: impl Iterator<Item = (String, Vec<u8>)>) -> usize {
    let mut refused = 0;
    for (label, bytes) in mutants {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        let output = dir.join("m.csv");
        let _ = std::fs::remove_file(&output);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        if let Err(error) = convert(&path, &output, &options, |_| {}) {
            refused += 1;
            assert_in_our_words(&error, &label);
        }
        if let Err(error) = iqleb_core::inspect(&path, None) {
            assert_in_our_words(&error, &label);
        }
    }
    refused
}

fn flips(bytes: &[u8]) -> impl Iterator<Item = (String, Vec<u8>)> + '_ {
    (0..bytes.len()).map(|position| {
        let mut mutant = bytes.to_vec();
        mutant[position] ^= 0xFF;
        (format!("flip {position}"), mutant)
    })
}

#[test]
fn every_flipped_byte_is_refused_in_our_words_or_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = encode();
    let refused = sweep(dir.path(), "m.arrow", flips(&bytes));
    assert!(refused > 100, "{refused}");
}

fn cuts(bytes: &[u8]) -> impl Iterator<Item = (String, Vec<u8>)> + '_ {
    (0..bytes.len()).map(|length| (format!("cut {length}"), bytes[..length].to_vec()))
}

#[test]
fn every_truncation_is_refused_in_our_words() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = encode();
    let refused = sweep(dir.path(), "m.arrow", cuts(&bytes));
    assert_eq!(refused, bytes.len());
}
