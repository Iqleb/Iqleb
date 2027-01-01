use crate::common::ipc_file::ipc_file;
use arrow::array::{
    ArrayRef, Int64Array, ListArray, MapArray, RecordBatch, StringArray, StructArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use parquet::arrow::ArrowWriter;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy)]
enum Shape {
    List,
    Map,
    ListOfLists,
}

fn leaf(text: bool) -> ArrayRef {
    if text {
        Arc::new(StringArray::from(vec!["x", "y"]))
    } else {
        Arc::new(Int64Array::from(vec![5, 6]))
    }
}

fn column(shape: Shape, text: bool) -> ArrayRef {
    let values = leaf(text);
    let b = Arc::new(Field::new("b", values.data_type().clone(), false));
    let a = Arc::new(Field::new(
        "a",
        DataType::Struct(vec![b.clone()].into()),
        false,
    ));
    let inner = StructArray::new(vec![b].into(), vec![values], None);
    let element_type = DataType::Struct(vec![a.clone()].into());
    let element = Arc::new(StructArray::new(
        vec![a].into(),
        vec![Arc::new(inner) as ArrayRef],
        Some(NullBuffer::from(vec![true, false])),
    )) as ArrayRef;
    let item = |nullable| Arc::new(Field::new("item", element_type.clone(), nullable));
    match shape {
        Shape::List => Arc::new(ListArray::new(
            item(true),
            OffsetBuffer::new(vec![0, 2].into()),
            element,
            None,
        )),
        Shape::ListOfLists => {
            let inner_list = Arc::new(ListArray::new(
                item(true),
                OffsetBuffer::new(vec![0, 2].into()),
                element,
                None,
            )) as ArrayRef;
            Arc::new(ListArray::new(
                Arc::new(Field::new("item", inner_list.data_type().clone(), true)),
                OffsetBuffer::new(vec![0, 1].into()),
                inner_list,
                None,
            ))
        }
        Shape::Map => {
            let keys = Arc::new(StringArray::from(vec!["k", "l"])) as ArrayRef;
            let fields = vec![
                Arc::new(Field::new("key", DataType::Utf8, false)),
                Arc::new(Field::new("value", element_type, true)),
            ];
            let entries = StructArray::new(fields.clone().into(), vec![keys, element], None);
            Arc::new(MapArray::new(
                Arc::new(Field::new(
                    "entries",
                    DataType::Struct(fields.into()),
                    false,
                )),
                OffsetBuffer::new(vec![0, 2].into()),
                entries,
                None,
                false,
            ))
        }
    }
}

fn parquet_with(dir: &Path, shape: Shape, text: bool) -> PathBuf {
    let array = column(shape, text);
    let schema = Arc::new(Schema::new(vec![Field::new(
        "c",
        array.data_type().clone(),
        true,
    )]));
    let batch = arrow::array::RecordBatch::try_new(schema.clone(), vec![array]).unwrap();
    let path = dir.join("nested.parquet");
    let mut writer = ArrowWriter::try_new(File::create(&path).unwrap(), schema, None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    path
}

fn convert_to(input: &Path, to: OutputFormat, name: &str) -> PathBuf {
    let output = input.with_file_name(name);
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap();
    output
}

fn jsonl(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn round_trips(shape: Shape, text: bool) {
    let dir = tempfile::tempdir().unwrap();
    let parquet = parquet_with(dir.path(), shape, text);
    let expected = jsonl(&convert_to(&parquet, OutputFormat::Jsonl, "expected.jsonl"));
    let arrow = convert_to(&parquet, OutputFormat::Arrow, "nested.arrow");
    assert_eq!(inspect(&arrow, None).unwrap().row_count, Some(1));
    assert_eq!(
        jsonl(&convert_to(&arrow, OutputFormat::Jsonl, "again.jsonl")),
        expected
    );
    convert_to(&arrow, OutputFormat::Parquet, "again.parquet");
    let reader =
        arrow::ipc::reader::FileReader::try_new(File::open(&arrow).unwrap(), None).unwrap();
    for batch in reader {
        batch.unwrap();
    }
}

#[test]
fn a_required_struct_under_a_null_list_element_reads_back_from_arrow_ipc() {
    round_trips(Shape::List, false);
    round_trips(Shape::List, true);
}

#[test]
fn a_required_struct_under_a_null_map_value_reads_back_from_arrow_ipc() {
    round_trips(Shape::Map, false);
    round_trips(Shape::Map, true);
}

#[test]
fn a_required_struct_under_a_null_nested_list_element_reads_back_from_arrow_ipc() {
    round_trips(Shape::ListOfLists, false);
    round_trips(Shape::ListOfLists, true);
}

const INCONSISTENT: &str = "the data of a column in the Arrow IPC file is inconsistent";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/arrow-required-nested")
        .join(name)
}

fn csv_of(input: &Path) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).map_err(|e| e.to_string())?;
    inspect(input, None).map_err(|e| e.to_string())?;
    Ok(std::fs::read_to_string(output).unwrap())
}

#[test]
fn a_required_child_null_under_a_null_element_reads_without_a_validity_bit_on_its_parent() {
    let csv = csv_of(&fixture("child_null_under_null_element.arrow")).unwrap();
    assert_eq!(csv.trim_end(), "c\n[null]");
}

#[test]
fn a_required_child_null_under_a_null_fixed_size_list_reads() {
    let csv = csv_of(&fixture("child_null_under_null_fixed_size_list.arrow")).unwrap();
    assert!(csv.starts_with("c\n"), "{csv}");
    assert_eq!(csv.lines().count(), 3, "{csv}");
}

#[test]
fn a_null_in_a_required_child_item_or_top_level_field_is_refused() {
    for name in [
        "child_null_under_valid_element.arrow",
        "child_null_beside_null_element.arrow",
        "null_item_in_required_list_item.arrow",
        "top_level_null.arrow",
    ] {
        let error = csv_of(&fixture(name)).unwrap_err();
        assert!(error.contains(INCONSISTENT), "{name}: {error}");
    }
}

fn list_file(patch: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let values = Int64Array::from(vec![1_i64, 2, 3]);
    let list = ListArray::new(
        Arc::new(Field::new("item", DataType::Int64, true)),
        OffsetBuffer::new(vec![0, 2, 3].into()),
        Arc::new(values),
        None,
    );
    let batch = RecordBatch::try_from_iter(vec![("c", Arc::new(list) as ArrayRef)]).unwrap();
    let mut out = ipc_file(&batch);
    patch(&mut out);
    out
}

fn offsets_at(data: &[u8]) -> usize {
    let pattern: Vec<u8> = [0_i32, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
    data.windows(pattern.len())
        .position(|window| window == pattern)
        .unwrap()
}

fn refused_list(patch: impl Fn(&mut Vec<u8>)) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("list.arrow");
    std::fs::write(&input, list_file(patch)).unwrap();
    csv_of(&input).unwrap_err()
}

#[test]
fn offsets_that_are_not_monotonic_are_refused() {
    let error = refused_list(|data| {
        let at = offsets_at(data) + 4;
        data[at..at + 4].copy_from_slice(&3_i32.to_le_bytes());
        data[at + 4..at + 8].copy_from_slice(&2_i32.to_le_bytes());
    });
    assert!(error.contains("isn't valid"), "{error}");
}

#[test]
fn offsets_past_the_child_length_are_refused() {
    let error = refused_list(|data| {
        let at = offsets_at(data) + 8;
        data[at..at + 4].copy_from_slice(&9_i32.to_le_bytes());
    });
    assert!(
        error.contains("isn't valid") || error.contains("out of bounds"),
        "{error}"
    );
}

#[test]
fn the_unpatched_list_file_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("list.arrow");
    std::fs::write(&input, list_file(|_| {})).unwrap();
    assert!(csv_of(&input).is_ok());
}
