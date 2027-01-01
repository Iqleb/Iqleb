use crate::common;
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{
    ArrayRef, BinaryArray, BinaryBuilder, DictionaryArray, Int32Array, Int32Builder, Int64Array,
    LargeBinaryArray, ListBuilder, MapBuilder, RecordBatch, StringArray, StringBuilder,
    StructArray, TimestampNanosecondArray,
};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use iqleb_core::{inspect, OutputFormat, UiType};
use parquet::arrow::{encode_arrow_schema, ArrowWriter, ARROW_SCHEMA_META_KEY};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn write_with_hint(path: &Path, data: &[(&str, ArrayRef)], hint: &[(&str, DataType)]) {
    let schema = Arc::new(Schema::new(
        data.iter()
            .map(|(name, array)| Field::new(*name, array.data_type().clone(), true))
            .collect::<Vec<_>>(),
    ));
    let hint_schema = Schema::new(
        hint.iter()
            .map(|(name, data_type)| Field::new(*name, data_type.clone(), true))
            .collect::<Vec<_>>(),
    );
    let properties = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new(
            ARROW_SCHEMA_META_KEY.to_string(),
            encode_arrow_schema(&hint_schema),
        )]))
        .build();
    let options = parquet::arrow::arrow_writer::ArrowWriterOptions::new()
        .with_properties(properties)
        .with_skip_arrow_metadata(true);
    let batch = RecordBatch::try_new(
        schema.clone(),
        data.iter().map(|(_, array)| array.clone()).collect(),
    )
    .unwrap();
    let mut writer =
        ArrowWriter::try_new_with_options(File::create(path).unwrap(), schema, options).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
}

fn csv_with_hint(data: &[(&str, ArrayRef)], hint: &[(&str, DataType)]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hinted.parquet");
    write_with_hint(&path, data, hint);
    std::fs::read_to_string(common::convert_to(&path, OutputFormat::Csv)).unwrap()
}

fn binary() -> ArrayRef {
    Arc::new(BinaryArray::from_vec(vec![b"\x00\x01"]))
}

fn list() -> ArrayRef {
    let mut builder = ListBuilder::new(Int32Builder::new());
    builder.values().append_value(1);
    builder.values().append_value(2);
    builder.append(true);
    Arc::new(builder.finish())
}

fn item() -> Arc<Field> {
    Arc::new(Field::new("item", DataType::Int32, true))
}

fn large_binary() -> ArrayRef {
    Arc::new(LargeBinaryArray::from_vec(vec![b"\x00\x01"]))
}

fn dictionary_binary() -> ArrayRef {
    Arc::new(DictionaryArray::new(Int32Array::from(vec![0]), binary()))
}

fn dictionary_of(value: DataType) -> DataType {
    DataType::Dictionary(Box::new(DataType::Int32), Box::new(value))
}

fn list_of_binary() -> ArrayRef {
    let mut builder = ListBuilder::new(BinaryBuilder::new());
    builder.values().append_value(b"\x00\x01");
    builder.append(true);
    Arc::new(builder.finish())
}

fn text_item(data_type: fn(Arc<Field>) -> DataType) -> DataType {
    data_type(Arc::new(Field::new("item", DataType::Utf8, true)))
}

#[test]
fn utf8_hint_on_binary_column_is_not_applied() {
    for data in [binary(), large_binary(), dictionary_binary()] {
        for hint in [
            DataType::Utf8,
            DataType::LargeUtf8,
            DataType::Utf8View,
            dictionary_of(DataType::Utf8),
            dictionary_of(DataType::LargeUtf8),
        ] {
            assert_eq!(
                csv_with_hint(&[("b", data.clone())], &[("b", hint.clone())]),
                "b\nbase64:AAE=\n",
                "{} hinted as {hint}",
                data.data_type()
            );
        }
    }
}

#[test]
fn binary_hint_on_text_column_is_not_applied() {
    let text: ArrayRef = Arc::new(StringArray::from(vec!["abc"]));
    for hint in [DataType::Binary, DataType::LargeBinary] {
        assert_eq!(
            csv_with_hint(&[("s", text.clone())], &[("s", hint.clone())]),
            "s\nabc\n",
            "{hint}"
        );
    }
}

#[test]
fn utf8_hint_on_binary_list_items_is_not_applied() {
    for hint in [
        text_item(DataType::List),
        text_item(DataType::LargeList),
        text_item(|item| DataType::FixedSizeList(item, 1)),
        text_item(DataType::ListView),
        text_item(DataType::LargeListView),
        DataType::List(Arc::new(Field::new(
            "item",
            dictionary_of(DataType::Utf8),
            true,
        ))),
    ] {
        assert_eq!(
            csv_with_hint(&[("l", list_of_binary())], &[("l", hint.clone())]),
            "l\n\"[\"\"base64:AAE=\"\"]\"\n",
            "{hint}"
        );
    }
}

#[test]
fn utf8_hint_on_binary_map_values_is_not_applied() {
    let mut builder = MapBuilder::new(None, StringBuilder::new(), BinaryBuilder::new());
    builder.keys().append_value("k");
    builder.values().append_value(b"\x00\x01");
    builder.append(true).unwrap();
    let map: ArrayRef = Arc::new(builder.finish());
    let hint = DataType::Map(
        Arc::new(Field::new(
            "entries",
            DataType::Struct(
                vec![
                    Field::new("keys", DataType::Utf8, false),
                    Field::new("values", DataType::Utf8, true),
                ]
                .into(),
            ),
            false,
        )),
        false,
    );
    assert_eq!(
        csv_with_hint(&[("m", map)], &[("m", hint)]),
        "m\n\"{\"\"k\"\":\"\"base64:AAE=\"\"}\"\n"
    );
}

#[test]
fn hints_inside_a_struct_apply_to_the_field_in_the_same_position() {
    let text: ArrayRef = Arc::new(StringArray::from(vec!["x"]));
    let record: ArrayRef = Arc::new(StructArray::from(vec![
        (Arc::new(Field::new("a", DataType::Binary, true)), binary()),
        (Arc::new(Field::new("b", DataType::Utf8, true)), text),
    ]));
    let hinted = |first: DataType, second: DataType| {
        DataType::Struct(vec![Field::new("a", first, true), Field::new("b", second, true)].into())
    };
    for hint in [
        hinted(DataType::Utf8, DataType::LargeUtf8),
        hinted(DataType::LargeUtf8, DataType::Utf8),
        hinted(DataType::Utf8View, DataType::Utf8View),
    ] {
        assert_eq!(
            csv_with_hint(&[("s", record.clone())], &[("s", hint.clone())]),
            "s\n\"{\"\"a\"\":\"\"base64:AAE=\"\",\"\"b\"\":\"\"x\"\"}\"\n",
            "{hint}"
        );
    }
}

#[test]
fn list_hint_on_a_non_list_column_is_not_applied() {
    let numbers: ArrayRef = Arc::new(Int32Array::from(vec![3]));
    for hint in [
        DataType::List(item()),
        DataType::LargeList(item()),
        DataType::FixedSizeList(item(), 1),
        DataType::ListView(item()),
    ] {
        assert_eq!(
            csv_with_hint(&[("n", numbers.clone())], &[("n", hint.clone())]),
            "n\n3\n",
            "{hint}"
        );
        assert_eq!(
            csv_with_hint(&[("b", binary())], &[("b", hint.clone())]),
            "b\nbase64:AAE=\n",
            "{hint}"
        );
    }
}

#[test]
fn list_hints_over_a_list_keep_the_values_of_the_list() {
    let empty: ArrayRef = {
        let mut builder = ListBuilder::new(Int32Builder::new());
        builder.append(true);
        Arc::new(builder.finish())
    };
    for hint in [
        DataType::FixedSizeList(item(), 2),
        DataType::FixedSizeList(item(), 3),
        DataType::ListView(item()),
        DataType::LargeListView(item()),
    ] {
        assert_eq!(
            csv_with_hint(&[("l", list())], &[("l", hint.clone())]),
            "l\n\"[1,2]\"\n",
            "{hint}"
        );
        assert_eq!(
            csv_with_hint(&[("l", empty.clone())], &[("l", hint.clone())]),
            "l\n[]\n",
            "{hint}"
        );
    }
}

#[test]
fn list_hints_over_a_list_inspect_as_nested() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hinted.parquet");
    for hint in [
        DataType::FixedSizeList(item(), 2),
        DataType::ListView(item()),
        DataType::LargeListView(item()),
        DataType::LargeList(item()),
    ] {
        write_with_hint(&path, &[("l", list())], &[("l", hint.clone())]);
        let column = &inspect(&path, None).unwrap().columns[0];
        assert_eq!(column.ui_type, UiType::Nested, "{hint}");
        assert_eq!(column.arrow_type, "List(Int64)", "{hint}");
    }
}

#[test]
fn item_hints_inside_list_hints_refine_the_items() {
    let mut builder = ListBuilder::new(arrow::array::Int64Builder::new());
    builder.values().append_value(86_400);
    builder.append(true);
    let seconds: ArrayRef = Arc::new(builder.finish());
    let items = || {
        Arc::new(Field::new(
            "item",
            DataType::Timestamp(TimeUnit::Second, None),
            true,
        ))
    };
    for hint in [
        DataType::List(items()),
        DataType::LargeList(items()),
        DataType::FixedSizeList(items(), 1),
        DataType::ListView(items()),
        DataType::LargeListView(items()),
    ] {
        assert_eq!(
            csv_with_hint(&[("l", seconds.clone())], &[("l", hint.clone())]),
            "l\n\"[\"\"1970-01-02T00:00:00\"\"]\"\n",
            "{hint}"
        );
    }
}

#[test]
fn timestamp_hint_in_another_unit_than_the_column_is_not_applied() {
    let nanos: ArrayRef = Arc::new(TimestampNanosecondArray::from(vec![2_000_000_000]));
    for unit in [
        TimeUnit::Second,
        TimeUnit::Millisecond,
        TimeUnit::Microsecond,
    ] {
        for hint in [
            DataType::Timestamp(unit, None),
            DataType::Timestamp(unit, Some("+02:00".into())),
            dictionary_of(DataType::Timestamp(unit, None)),
        ] {
            assert_eq!(
                csv_with_hint(&[("t", nanos.clone())], &[("t", hint.clone())]),
                "t\n1970-01-01T00:00:02\n",
                "{hint}"
            );
        }
    }
}

#[test]
fn time_hint_over_a_plain_int64_column_is_not_applied() {
    let ticks: ArrayRef = Arc::new(Int64Array::from(vec![5_000_000_000]));
    for unit in [TimeUnit::Microsecond, TimeUnit::Nanosecond] {
        assert_eq!(
            csv_with_hint(&[("t", ticks.clone())], &[("t", DataType::Time64(unit))]),
            "t\n5000000000\n"
        );
    }
}

#[test]
fn dictionary_hint_over_a_plain_int64_column_applies_its_value_type() {
    let seconds: ArrayRef = Arc::new(Int64Array::from(vec![86_400]));
    assert_eq!(
        csv_with_hint(
            &[("t", seconds)],
            &[(
                "t",
                dictionary_of(DataType::Timestamp(TimeUnit::Second, None))
            )]
        ),
        "t\n1970-01-02T00:00:00\n"
    );
}

#[test]
fn hints_that_refine_the_column_are_applied() {
    let text: ArrayRef = Arc::new(StringArray::from(vec!["abc"]));
    let seconds: ArrayRef = Arc::new(Int64Array::from(vec![86_400]));
    let narrow: ArrayRef = Arc::new(Int32Array::from(vec![3]));
    assert_eq!(
        csv_with_hint(&[("s", text)], &[("s", DataType::LargeUtf8)]),
        "s\nabc\n"
    );
    assert_eq!(
        csv_with_hint(&[("b", binary())], &[("b", DataType::LargeBinary)]),
        "b\nbase64:AAE=\n"
    );
    assert_eq!(
        csv_with_hint(
            &[("t", seconds)],
            &[("t", DataType::Timestamp(TimeUnit::Second, None))]
        ),
        "t\n1970-01-02T00:00:00\n"
    );
    assert_eq!(
        csv_with_hint(
            &[("t", narrow)],
            &[("t", DataType::Time32(TimeUnit::Second))]
        ),
        "t\n00:00:03\n"
    );
}

fn written_by_arrow_rs(columns: Vec<(&str, ArrayRef)>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("written.parquet");
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    std::fs::read_to_string(common::convert_to(&path, OutputFormat::Csv)).unwrap()
}

#[test]
fn hints_arrow_rs_writes_for_flat_types_still_apply() {
    use arrow::array::{
        Date64Array, Decimal128Array, Decimal256Array, DurationMillisecondArray, LargeBinaryArray,
        LargeStringArray, Time32SecondArray, Time64NanosecondArray, TimestampMillisecondArray,
        TimestampNanosecondArray,
    };
    use arrow::datatypes::i256;
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("large_text", Arc::new(LargeStringArray::from(vec!["a"]))),
        (
            "large_bytes",
            Arc::new(LargeBinaryArray::from_vec(vec![b"\x00"])),
        ),
        ("date64", Arc::new(Date64Array::from(vec![86_400_000]))),
        ("time32", Arc::new(Time32SecondArray::from(vec![3]))),
        (
            "time64",
            Arc::new(Time64NanosecondArray::from(vec![5_000_000_000])),
        ),
        (
            "duration",
            Arc::new(DurationMillisecondArray::from(vec![1500])),
        ),
        (
            "zoned",
            Arc::new(TimestampMillisecondArray::from(vec![0]).with_timezone("+02:00")),
        ),
        (
            "nanos",
            Arc::new(TimestampNanosecondArray::from(vec![1_000])),
        ),
        (
            "wide_decimal",
            Arc::new(
                Decimal256Array::from(vec![i256::from_i128(125)])
                    .with_precision_and_scale(40, 2)
                    .unwrap(),
            ),
        ),
        (
            "decimal",
            Arc::new(
                Decimal128Array::from(vec![125])
                    .with_precision_and_scale(10, 2)
                    .unwrap(),
            ),
        ),
    ];
    assert_eq!(
        written_by_arrow_rs(columns),
        "large_text,large_bytes,date64,time32,time64,duration,zoned,nanos,wide_decimal,decimal\na,base64:AA==,1970-01-02,00:00:03,00:00:05,PT1.5S,1970-01-01T00:00:00,1970-01-01T00:00:00.000001,1.25,1.25\n"
    );
}
