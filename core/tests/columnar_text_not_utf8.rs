use crate::common;
use crate::common::error_fields::convert_error;
use crate::common::options::options_for;
use crate::common::parquet_footer::{parquet_bytes, refooted, Thrift};

use apache_avro::types::Value;
use apache_avro::{Schema, Writer};
use arrow::array::{
    ArrayRef, BinaryArray, DictionaryArray, Int32Array, Int64Array, LargeListArray,
    LargeListViewArray, LargeStringArray, ListArray, ListBuilder, ListViewArray, MapBuilder,
    RecordBatch, RunArray, StringArray, StringBuilder, StringViewArray, StructArray,
};
use arrow::buffer::{OffsetBuffer, ScalarBuffer};
use arrow::datatypes::{DataType, Field, Int32Type, Schema as ArrowSchema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_writer::ArrowWriterOptions;
use parquet::arrow::{encode_arrow_schema, ArrowWriter, ARROW_SCHEMA_META_KEY};
use parquet::basic::Encoding;
use parquet::file::metadata::KeyValue;
use parquet::file::properties::{EnabledStatistics, WriterProperties, WriterPropertiesBuilder};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MARKER: &[u8] = b"QQQQ";
const INVALID: &[u8] = b"\xff\xfe\xfd\xfc";
const BANNED: [&str; 5] = [
    "Parquet argument error",
    "Invalid argument error",
    "Invalid utf-8 string",
    "non UTF-8 data",
    "Invalid UTF8",
];

fn names(count: usize, marked: &[usize]) -> Vec<String> {
    (0..count)
        .map(|i| {
            if marked.contains(&i) {
                "QQQQ".to_string()
            } else {
                format!("name{i}")
            }
        })
        .collect()
}

fn id_and(name: ArrayRef) -> RecordBatch {
    let ids: ArrayRef = Arc::new(Int64Array::from_iter_values(0..name.len() as i64));
    RecordBatch::try_from_iter([("id", ids), ("name", name)]).unwrap()
}

fn nested(kind: &str) -> RecordBatch {
    let text = |marked: bool| if marked { "QQQQ" } else { "ok" };
    let mut tags = ListBuilder::new(StringBuilder::new());
    tags.values().append_value("a");
    tags.values().append_value(text(kind == "list"));
    tags.append(true);
    let mut pairs = MapBuilder::new(None, StringBuilder::new(), StringBuilder::new());
    pairs.keys().append_value(text(kind == "key"));
    pairs.values().append_value(text(kind == "value"));
    pairs.append(true).unwrap();
    let person = StructArray::from(vec![
        (
            Arc::new(Field::new("age", DataType::Int32, true)),
            Arc::new(Int32Array::from(vec![7])) as ArrayRef,
        ),
        (
            Arc::new(Field::new("name", DataType::Utf8, true)),
            Arc::new(StringArray::from(vec![text(kind == "struct")])) as ArrayRef,
        ),
    ]);
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("id", Arc::new(Int64Array::from(vec![1]))),
        ("tags", Arc::new(tags.finish())),
        ("person", Arc::new(person)),
        ("pairs", Arc::new(pairs.finish())),
    ];
    RecordBatch::try_from_iter(columns).unwrap()
}

fn dictionary() -> RecordBatch {
    let values = StringArray::from(vec!["fine", "QQQQ"]);
    let keys = Int32Array::from(vec![0, 1, 0, 0, 0, 0]);
    id_and(Arc::new(
        DictionaryArray::<Int32Type>::try_new(keys, Arc::new(values)).unwrap(),
    ))
}

fn spoil(mut bytes: Vec<u8>) -> Vec<u8> {
    let mut found = 0;
    let mut at = 0;
    while at + MARKER.len() <= bytes.len() {
        if &bytes[at..at + MARKER.len()] == MARKER {
            bytes[at..at + MARKER.len()].copy_from_slice(INVALID);
            found += 1;
            at += MARKER.len();
        } else {
            at += 1;
        }
    }
    assert!(found > 0, "the marker is not in the file");
    bytes
}

fn parquet(dir: &Path, name: &str, batch: &RecordBatch, group_rows: usize) -> PathBuf {
    let properties = WriterProperties::builder()
        .set_statistics_enabled(EnabledStatistics::None)
        .set_max_row_group_row_count(Some(group_rows))
        .build();
    let bytes = parquet_bytes(batch, Some(properties));
    common::write_file(dir, name, spoil(bytes))
}

fn arrow_file(dir: &Path, name: &str, batches: &[RecordBatch]) -> PathBuf {
    let mut bytes = Vec::new();
    let mut writer = FileWriter::try_new(&mut bytes, &batches[0].schema()).unwrap();
    for batch in batches {
        writer.write(batch).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    common::write_file(dir, name, spoil(bytes))
}

fn avro_file(dir: &Path, name: &str, schema: &str, rows: Vec<Value>) -> PathBuf {
    let schema = Schema::parse_str(schema).unwrap();
    let mut writer = Writer::new(&schema, Vec::new()).unwrap();
    for row in rows {
        writer.append_value(row).unwrap();
    }
    common::write_file(dir, name, spoil(writer.into_inner().unwrap()))
}

fn avro_names(count: usize, marked: usize) -> Vec<Value> {
    names(count, &[marked])
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            Value::Record(vec![
                ("id".to_string(), Value::Long(i as i64)),
                ("name".to_string(), Value::String(name)),
            ])
        })
        .collect()
}

const FLAT_AVRO: &str = r#"{"type":"record","name":"r","fields":[{"name":"id","type":"long"},{"name":"name","type":"string"}]}"#;

fn views(kind: &str) -> RecordBatch {
    let text: ArrayRef = Arc::new(StringViewArray::from(names(3, &[2])));
    let item = Arc::new(Field::new("item", DataType::Utf8View, true));
    let column: ArrayRef = match kind {
        "plain" => text,
        "list" => Arc::new(ListArray::new(
            item,
            OffsetBuffer::from_lengths([2, 1]),
            text,
            None,
        )),
        "struct" => Arc::new(StructArray::from(vec![(
            Arc::new(Field::new("inner", DataType::Utf8View, true)),
            text,
        )])),
        "list_view" => Arc::new(ListViewArray::new(
            item,
            ScalarBuffer::from(vec![0i32, 2]),
            ScalarBuffer::from(vec![2i32, 1]),
            text,
            None,
        )),
        "large_list_view" => Arc::new(LargeListViewArray::new(
            item,
            ScalarBuffer::from(vec![0i64, 2]),
            ScalarBuffer::from(vec![2i64, 1]),
            text,
            None,
        )),
        _ => Arc::new(
            RunArray::<Int32Type>::try_new(
                &Int32Array::from(vec![1, 3]),
                &StringViewArray::from(names(2, &[1])),
            )
            .unwrap(),
        ),
    };
    RecordBatch::try_from_iter([("name", column)]).unwrap()
}

const DATA_OUTPUTS: [OutputFormat; 9] = [
    OutputFormat::Parquet,
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::DelimitedText,
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Xlsx,
    OutputFormat::Ods,
];

fn assert_refused_everywhere(path: &Path, column: &str, place: &str) {
    assert_refused(path, column, Some(place));
    for to in DATA_OUTPUTS {
        let options = options_for(to);
        let output = path.with_extension(to.extension());
        let error = iqleb_core::convert(path, &output, &options, |_| {}).unwrap_err();
        assert_eq!(error.kind(), "read-failed", "{to:?}: {error}");
        assert!(error
            .fields()
            .contains(&("detailTag", "column-text-not-utf8".to_string())));
        assert!(!output.exists(), "{to:?}");
    }
}

fn assert_refused(path: &Path, column: &str, place: Option<&str>) {
    let error = convert_error(path);
    let message = error.to_string();
    for banned in BANNED {
        assert!(!message.contains(banned), "{banned}: {message}");
    }
    let file = path.display();
    let expected = match place {
        Some(place) => format!(
            "Failed while reading '{file}': column '{column}' holds a string that isn't valid UTF-8 ({place}). Iqleb doesn't replace bytes; have the file's writer store the text as UTF-8 and try again"
        ),
        None => format!(
            "Failed while reading '{file}': column '{column}' holds a string that isn't valid UTF-8. Iqleb doesn't replace bytes; have the file's writer store the text as UTF-8 and try again"
        ),
    };
    assert_eq!(message, expected);
    assert_eq!(error.kind(), "read-failed");
    let fields = error.fields();
    assert!(fields.contains(&("detailTag", "column-text-not-utf8".to_string())));
    assert!(fields.contains(&("column", column.to_string())));
    assert_eq!(
        iqleb_core::inspect(path, None).unwrap_err().to_string(),
        message
    );
}

#[test]
fn a_parquet_string_that_is_not_utf8_names_its_column_and_row() {
    let dir = tempfile::tempdir().unwrap();
    for marked in [0, 3, 4, 7] {
        let batch = id_and(Arc::new(StringArray::from(names(8, &[marked]))));
        let path = parquet(dir.path(), &format!("flat{marked}.parquet"), &batch, 4);
        assert_refused(&path, "name", Some(&format!("row {}", marked + 1)));
    }
}

#[test]
fn a_parquet_large_string_that_is_not_utf8_names_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let batch = id_and(Arc::new(LargeStringArray::from(names(8, &[5]))));
    let path = parquet(dir.path(), "large.parquet", &batch, 4);
    assert_refused(&path, "name", Some("row 6"));
}

#[test]
fn a_dictionary_encoded_parquet_string_that_is_not_utf8_names_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let path = parquet(dir.path(), "dictionary.parquet", &dictionary(), 4);
    assert_refused(&path, "name", Some("row 2"));
}

#[test]
fn a_nested_parquet_string_that_is_not_utf8_names_its_path() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, column) in [
        ("list", "tags"),
        ("struct", "person.name"),
        ("key", "pairs"),
        ("value", "pairs"),
    ] {
        let path = parquet(dir.path(), &format!("{kind}.parquet"), &nested(kind), 4);
        assert_refused(&path, column, Some("row 1"));
    }
}

#[test]
fn an_arrow_string_that_is_not_utf8_names_its_column_and_record_batch() {
    let dir = tempfile::tempdir().unwrap();
    let good = id_and(Arc::new(StringArray::from(names(3, &[]))));
    let bad = id_and(Arc::new(StringArray::from(names(3, &[2]))));
    let path = arrow_file(dir.path(), "batches.arrow", &[good.clone(), bad.clone()]);
    assert_refused(&path, "name", Some("record batch 1"));
    let path = arrow_file(dir.path(), "first.arrow", &[bad, good]);
    assert_refused(&path, "name", Some("record batch 0"));
}

#[test]
fn an_arrow_large_string_that_is_not_utf8_names_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let batch = id_and(Arc::new(LargeStringArray::from(names(4, &[1]))));
    let path = arrow_file(dir.path(), "large.arrow", &[batch]);
    assert_refused(&path, "name", Some("record batch 0"));
}

#[test]
fn a_dictionary_encoded_arrow_string_that_is_not_utf8_names_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let path = arrow_file(dir.path(), "dictionary.arrow", &[dictionary()]);
    assert_refused(&path, "name", None);
}

#[test]
fn a_nested_arrow_string_that_is_not_utf8_names_its_path() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, column) in [
        ("list", "tags"),
        ("struct", "person.name"),
        ("key", "pairs"),
        ("value", "pairs"),
    ] {
        let path = arrow_file(dir.path(), &format!("{kind}.arrow"), &[nested(kind)]);
        assert_refused(&path, column, Some("record batch 0"));
    }
}

#[test]
fn an_arrow_view_string_that_is_not_utf8_names_its_path() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, column) in [
        ("plain", "name"),
        ("list", "name"),
        ("struct", "name.inner"),
        ("list_view", "name"),
        ("large_list_view", "name"),
        ("run_end", "name"),
    ] {
        let path = arrow_file(dir.path(), &format!("{kind}.arrow"), &[views(kind)]);
        assert_refused_everywhere(&path, column, "record batch 0");
    }
}

#[test]
fn an_avro_string_that_is_not_utf8_names_its_column_and_row() {
    let dir = tempfile::tempdir().unwrap();
    for marked in [0, 4, 7] {
        let path = avro_file(
            dir.path(),
            &format!("flat{marked}.avro"),
            FLAT_AVRO,
            avro_names(8, marked),
        );
        assert_refused(&path, "name", Some(&format!("row {}", marked + 1)));
    }
}

#[test]
fn a_nested_avro_string_that_is_not_utf8_names_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let schema = r#"{"type":"record","name":"r","fields":[
        {"name":"tags","type":{"type":"array","items":"string"}},
        {"name":"person","type":{"type":"record","name":"p","fields":[{"name":"name","type":"string"}]}},
        {"name":"pairs","type":{"type":"map","values":"string"}},
        {"name":"maybe","type":["null","string"]}]}"#;
    let text = |marked: bool| Value::String(if marked { "QQQQ" } else { "ok" }.to_string());
    for (kind, column) in [
        ("list", "tags"),
        ("struct", "person.name"),
        ("value", "pairs"),
        ("key", "pairs"),
        ("union", "maybe"),
    ] {
        let key = if kind == "key" { "QQQQ" } else { "k" };
        let row = Value::Record(vec![
            ("tags".to_string(), Value::Array(vec![text(kind == "list")])),
            (
                "person".to_string(),
                Value::Record(vec![("name".to_string(), text(kind == "struct"))]),
            ),
            (
                "pairs".to_string(),
                Value::Map([(key.to_string(), text(kind == "value"))].into()),
            ),
            (
                "maybe".to_string(),
                Value::Union(1, Box::new(text(kind == "union"))),
            ),
        ]);
        let path = avro_file(dir.path(), &format!("{kind}.avro"), schema, vec![row]);
        assert_refused(&path, column, Some("row 1"));
    }
}

#[test]
fn a_columnar_file_whose_strings_are_utf8_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let batch = id_and(Arc::new(StringArray::from(names(8, &[]))));
    let properties = WriterProperties::builder().build();
    let bytes = parquet_bytes(&batch, Some(properties));
    let path = common::write_file(dir.path(), "fine.parquet", bytes);
    let out = common::convert_to(&path, OutputFormat::Csv);
    assert!(std::fs::read_to_string(out).unwrap().contains("name7"));
}

const SPLIT: [&[u8]; 3] = [b"a\xc3", b"\xa9", b"z"];

fn split_binary() -> ArrayRef {
    Arc::new(BinaryArray::from_iter_values(SPLIT))
}

fn split_list(large: bool) -> ArrayRef {
    let item = Arc::new(Field::new("item", DataType::Binary, true));
    let values = split_binary();
    if large {
        Arc::new(LargeListArray::new(
            item,
            OffsetBuffer::from_lengths([2, 1]),
            values,
            None,
        ))
    } else {
        Arc::new(ListArray::new(
            item,
            OffsetBuffer::from_lengths([2, 1]),
            values,
            None,
        ))
    }
}

fn split_file(dir: &Path, column: ArrayRef, hint: Option<DataType>) -> PathBuf {
    let properties = WriterProperties::builder().set_dictionary_enabled(false);
    split_file_with(dir, column, hint, properties)
}

fn one_page_split_file(dir: &Path, column: ArrayRef, hint: DataType) -> PathBuf {
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::DELTA_LENGTH_BYTE_ARRAY)
        .set_data_page_size_limit(usize::MAX)
        .set_data_page_row_count_limit(usize::MAX)
        .set_write_batch_size(usize::MAX / 2);
    split_file_with(dir, column, Some(hint), properties)
}

fn split_file_with(
    dir: &Path,
    column: ArrayRef,
    hint: Option<DataType>,
    properties: WriterPropertiesBuilder,
) -> PathBuf {
    let batch = RecordBatch::try_from_iter([("name", column)]).unwrap();
    let properties = properties
        .set_statistics_enabled(EnabledStatistics::None)
        .set_key_value_metadata(hint.map(|hint| {
            let schema = ArrowSchema::new(vec![Field::new("name", hint, false)]);
            vec![KeyValue::new(
                ARROW_SCHEMA_META_KEY.to_string(),
                encode_arrow_schema(&schema),
            )]
        }))
        .build();
    let options = ArrowWriterOptions::new()
        .with_properties(properties)
        .with_skip_arrow_metadata(true);
    let mut bytes = Vec::new();
    let mut writer =
        ArrowWriter::try_new_with_options(&mut bytes, batch.schema(), options).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let bytes = refooted(&bytes, |footer| {
        let Thrift::List(_, elements) = footer.field(2) else {
            panic!("not a list");
        };
        for element in elements {
            let Thrift::Struct(fields) = element else {
                panic!("not a struct");
            };
            if fields
                .iter()
                .any(|(id, value)| *id == 1 && value.int() == 6)
            {
                element.set(6, Thrift::I32(0));
            }
        }
    });
    common::write_file(dir, "split.parquet", bytes)
}

#[test]
fn a_parquet_character_split_across_two_values_is_refused_in_every_text_layout() {
    let large_item = Arc::new(Field::new("item", DataType::LargeUtf8, true));
    let item = Arc::new(Field::new("item", DataType::Utf8, true));
    for (case, column, hint) in [
        ("flat", split_binary(), None),
        ("large", split_binary(), Some(DataType::LargeUtf8)),
        ("list", split_list(false), Some(DataType::List(item))),
        (
            "large_list",
            split_list(true),
            Some(DataType::LargeList(large_item)),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = split_file(dir.path(), column, hint);
        let message = convert_error(&path).to_string();
        assert!(
            message.contains("column 'name' holds a string that isn't valid UTF-8 (row 1)"),
            "{case}: {message}"
        );
    }
}

#[test]
fn a_bad_parquet_string_after_a_batch_of_nulls_is_still_placed_by_row() {
    let dir = tempfile::tempdir().unwrap();
    let values: Vec<Option<&str>> = (0..9_000)
        .map(|row| match row {
            0..8_192 => None,
            8_499 => Some("QQQQ"),
            _ => Some("ok"),
        })
        .collect();
    let batch = id_and(Arc::new(StringArray::from(values)));
    let path = parquet(dir.path(), "late.parquet", &batch, 10_000);
    assert_refused(&path, "name", Some("row 8500"));
}

#[test]
fn a_bad_parquet_list_string_after_a_batch_of_empty_lists_is_still_placed_by_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut tags = ListBuilder::new(StringBuilder::new());
    for row in 0..9_000 {
        match row {
            0..8_192 => {}
            8_499 => {
                tags.values().append_value("a");
                tags.values().append_value("QQQQ");
            }
            _ => tags.values().append_value("ok"),
        }
        tags.append(true);
    }
    let batch = id_and(Arc::new(tags.finish()));
    let path = parquet(dir.path(), "late_list.parquet", &batch, 10_000);
    assert_refused(&path, "name", Some("row 8500"));
}

#[test]
fn a_bad_string_in_a_flat_page_of_millions_of_values_is_still_placed_by_row() {
    const ROWS: usize = 2 * 1024 * 1024 + 10;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long_page.parquet");
    let schema = Arc::new(
        parquet::schema::parser::parse_message_type("message m { required binary name (UTF8); }")
            .unwrap(),
    );
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_statistics_enabled(EnabledStatistics::None)
        .set_data_page_size_limit(usize::MAX)
        .set_data_page_row_count_limit(usize::MAX)
        .set_write_batch_size(ROWS)
        .build();
    let mut writer = parquet::file::writer::SerializedFileWriter::new(
        std::fs::File::create(&path).unwrap(),
        schema,
        Arc::new(properties),
    )
    .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let mut values = vec![parquet::data_type::ByteArray::from("a"); ROWS];
    values[ROWS - 1] = parquet::data_type::ByteArray::from(vec![0xFF]);
    column
        .typed::<parquet::data_type::ByteArrayType>()
        .write_batch(&values, None, None)
        .unwrap();
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    let message = convert_error(&path).to_string();
    assert!(message.contains(&format!("(row {ROWS})")), "{message}");
}

#[test]
fn a_character_split_inside_a_list_page_too_long_to_scan_is_placed_by_row_in_release_builds() {
    const FILLER: usize = 2 * 1024 * 1024 + 10;
    for large in [false, true] {
        let item = Arc::new(Field::new("item", DataType::Binary, false));
        let values: ArrayRef = Arc::new(BinaryArray::from_iter_values(
            std::iter::repeat_n(&b"a"[..], FILLER).chain(SPLIT),
        ));
        let text = if large {
            DataType::LargeUtf8
        } else {
            DataType::Utf8
        };
        let text = Arc::new(Field::new("item", text, false));
        let (column, hint): (ArrayRef, DataType) = if large {
            let lengths = OffsetBuffer::from_lengths([FILLER, 2, 1]);
            let list = LargeListArray::new(item, lengths, values, None);
            (Arc::new(list), DataType::LargeList(text))
        } else {
            let lengths = OffsetBuffer::from_lengths([FILLER, 2, 1]);
            let list = ListArray::new(item, lengths, values, None);
            (Arc::new(list), DataType::List(text))
        };
        let dir = tempfile::tempdir().unwrap();
        let path = one_page_split_file(dir.path(), column, hint);
        let message = convert_error(&path).to_string();
        if !cfg!(debug_assertions) {
            assert!(
                message.contains("column 'name' holds a string that isn't valid UTF-8 (row 2)"),
                "large {large}: {message}"
            );
        }
    }
}

fn list_rows(rows: usize, items: usize, bad: Option<usize>) -> RecordBatch {
    let mut list = ListBuilder::new(StringBuilder::new());
    for row in 0..rows {
        for _ in 0..items {
            list.values().append_value("a");
        }
        if bad == Some(row) {
            list.values().append_value("QQQQ");
        }
        list.append(true);
    }
    RecordBatch::try_from_iter([("name", Arc::new(list.finish()) as ArrayRef)]).unwrap()
}

#[test]
fn a_bad_string_is_placed_without_reading_the_row_groups_before_it_again() {
    const NAME: &str =
        "columnar_text_not_utf8::a_bad_string_is_placed_without_reading_the_row_groups_before_it_again";
    const CHILD: &str = "IQLEB_TEXT_LOOKUP_CHILD";
    if let Ok(path) = std::env::var(CHILD) {
        let message = convert_error(Path::new(&path)).to_string();
        assert!(message.contains("(row 8601)"), "{message}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let properties = WriterProperties::builder()
        .set_statistics_enabled(EnabledStatistics::None)
        .set_dictionary_enabled(false)
        .set_data_page_size_limit(usize::MAX)
        .set_data_page_row_count_limit(usize::MAX)
        .set_write_batch_size(usize::MAX / 2)
        .build();
    let first = list_rows(100, 20_000, None);
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, first.schema(), Some(properties)).unwrap();
    writer.write(&first).unwrap();
    writer.flush().unwrap();
    writer.write(&list_rows(9_000, 1, Some(8_500))).unwrap();
    writer.close().unwrap();
    let path = common::write_file(dir.path(), "two_groups.parquet", spoil(bytes));
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(CHILD, &path)
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .output()
        .unwrap();
    assert!(
        common::passed_one_test(&output),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
