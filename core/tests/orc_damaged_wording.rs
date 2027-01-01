use arrow::array::{Float64Array, Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use orc_rust::ArrowWriterBuilder;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

const LIBRARY_TEXT: [&str; 12] = [
    "External error",
    "Protobuf",
    "protobuf",
    "wire type",
    "Out of spec",
    "Arrow error",
    "Offset of",
    "deflate",
    "Failed to decode",
    "invalid writer timezone",
    "Invalid argument error",
    "Could not read",
];

fn write_orc(path: &Path) {
    let schema = Arc::new(Schema::new(vec![
        Field::new("i", DataType::Int64, false),
        Field::new("s", DataType::Utf8, true),
        Field::new("f", DataType::Float64, false),
    ]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from_iter_values(0..60)) as _,
            Arc::new(StringArray::from_iter_values(
                (0..60).map(|k| format!("s{k}")),
            )) as _,
            Arc::new(Float64Array::from_iter_values(
                (0..60).map(|k| k as f64 / 3.0),
            )) as _,
        ],
    )
    .expect("valid ORC test batch");
    let file = File::create(path).expect("create ORC fixture");
    let mut writer = ArrowWriterBuilder::new(file, schema)
        .try_build()
        .expect("create ORC writer");
    writer.write(&batch).expect("write ORC batch");
    writer.close().expect("close ORC fixture");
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
    let spoiled_text = error.kind() == "read-failed"
        && error
            .fields()
            .contains(&("detailTag", "column-text-not-utf8".to_string()));
    assert!(
        spoiled_text || ["invalid-data", "empty-input"].contains(&error.kind()),
        "{mutant}: {text}"
    );
}

fn sweep(dir: &Path, mutants: impl Iterator<Item = (String, Vec<u8>)>) -> usize {
    let mut refused = 0;
    for (name, bytes) in mutants {
        let path = dir.join("m.orc");
        std::fs::write(&path, &bytes).unwrap();
        let output = dir.join("m.csv");
        let _ = std::fs::remove_file(&output);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        if let Err(error) = convert(&path, &output, &options, |_| {}) {
            refused += 1;
            assert_in_our_words(&error, &name);
        }
        if let Err(error) = iqleb_core::inspect(&path, None) {
            assert_in_our_words(&error, &name);
        }
    }
    refused
}

#[test]
fn every_flipped_byte_is_refused_in_our_words_or_converts() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("ok.orc");
    write_orc(&original);
    let bytes = std::fs::read(&original).unwrap();
    let refused = sweep(
        dir.path(),
        (0..bytes.len()).map(|position| {
            let mut mutant = bytes.clone();
            mutant[position] ^= 0xFF;
            (format!("flip {position}"), mutant)
        }),
    );
    assert!(refused > 50, "{refused}");
}

#[test]
fn every_truncation_is_refused_in_our_words() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("ok.orc");
    write_orc(&original);
    let bytes = std::fs::read(&original).unwrap();
    let refused = sweep(
        dir.path(),
        (0..bytes.len()).map(|cut| (format!("cut {cut}"), bytes[..cut].to_vec())),
    );
    assert_eq!(refused, bytes.len());
}
