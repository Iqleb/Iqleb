use crate::common::ipc_file::ipc_file;
use arrow::array::{Array, ArrayData, Int32Array, MapArray, RecordBatch, StringArray};
use arrow::buffer::Buffer;
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use std::fs::File;
use std::sync::Arc;

fn map_bytes(key_nullable: bool, keys: Vec<Option<&str>>) -> Vec<u8> {
    let fields = vec![
        Arc::new(Field::new("key", DataType::Utf8, key_nullable)),
        Arc::new(Field::new("value", DataType::Int32, true)),
    ];
    let entries_type = DataType::Struct(fields.clone().into());
    let entries = ArrayData::builder(entries_type.clone())
        .len(2)
        .add_child_data(StringArray::from(keys).to_data())
        .add_child_data(Int32Array::from(vec![Some(1), None]).to_data())
        .build()
        .unwrap();
    let map_type = DataType::Map(Arc::new(Field::new("entries", entries_type, false)), false);
    let builder = ArrayData::builder(map_type)
        .len(1)
        .add_buffer(Buffer::from_slice_ref([0_i32, 2]))
        .add_child_data(entries);
    let data = if key_nullable {
        unsafe { builder.build_unchecked() }
    } else {
        builder.build().unwrap()
    };
    let column = MapArray::from(data);
    let schema = Arc::new(Schema::new(vec![Field::new(
        "m",
        column.data_type().clone(),
        true,
    )]));
    let batch = RecordBatch::try_new(schema, vec![Arc::new(column)]).unwrap();
    ipc_file(&batch)
}

fn null_key_bytes() -> Vec<u8> {
    let nullable = map_bytes(true, vec![Some("a"), Some("b")]);
    let required = map_bytes(false, vec![Some("a"), Some("b")]);
    assert_eq!(nullable.len(), required.len());
    let mut forged = map_bytes(true, vec![Some("a"), None]);
    let flipped: Vec<usize> = (0..nullable.len())
        .filter(|&at| nullable[at] != required[at])
        .collect();
    assert!(!flipped.is_empty());
    let half = nullable.len() / 2;
    for at in flipped {
        let target = if at < half {
            at
        } else {
            forged.len() - (nullable.len() - at)
        };
        forged[target] = required[at];
    }
    forged
}

#[test]
fn a_map_with_a_null_key_is_refused_as_inconsistent() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("null_key.arrow");
    std::fs::write(&input, null_key_bytes()).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(&input, &dir.path().join("out.csv"), &options, |_| {})
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("the data of a column in the Arrow IPC file is inconsistent"),
        "{error}"
    );
}

#[test]
fn a_map_with_a_required_key_converts_and_keeps_its_strict_schema() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("map.arrow");
    std::fs::write(&input, map_bytes(false, vec![Some("a"), Some("b")])).unwrap();
    assert_eq!(inspect(&input, None).unwrap().row_count, Some(1));
    let output = dir.path().join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(text.contains("\"a\""), "{text}");
    let parquet = dir.path().join("map.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    convert(&input, &parquet, &options, |_| {}).unwrap();
    let again = dir.path().join("again.arrow");
    let options = ConvertOptions {
        to: OutputFormat::Arrow,
        ..Default::default()
    };
    convert(&parquet, &again, &options, |_| {}).unwrap();
    let reader =
        arrow::ipc::reader::FileReader::try_new(File::open(&again).unwrap(), None).unwrap();
    let DataType::Map(entries, _) = reader.schema().field(0).data_type().clone() else {
        panic!("not a map");
    };
    let DataType::Struct(fields) = entries.data_type() else {
        panic!("entries not a struct");
    };
    assert!(!entries.is_nullable());
    assert!(!fields[0].is_nullable());
}
