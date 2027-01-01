use super::support::*;
use crate::common;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{
    Array, ArrayRef, FixedSizeBinaryArray, Int32Array, IntervalDayTimeArray,
    IntervalYearMonthArray, RecordBatch, StructArray,
};
use arrow::datatypes::{DataType, Field, IntervalDayTime, IntervalUnit, Schema};
use common::{convert_to, inspect};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use parquet::arrow::arrow_writer::ArrowWriterOptions;
use parquet::arrow::ArrowWriter;
use parquet::schema::parser::parse_message_type;
use parquet::schema::types::SchemaDescriptor;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn parquet_copy(input: &Path) -> PathBuf {
    let copy = input.with_file_name("copy.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    convert(input, &copy, &options, |_| {}).unwrap();
    copy
}

#[test]
fn parquet_intervals_keep_their_months_as_iso_8601_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("intervals.parquet");
    let periods = periods_with_a_null();
    let (first, second) = periods.split_at(2);
    write_parquet(&input, PARQUET_INTERVALS, &[first, second], None);

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(&jsonl).unwrap(),
        "{\"id\":1,\"iv\":\"P1Y\"}\n\
         {\"id\":2,\"iv\":\"P1M2DT3S\"}\n\
         {\"id\":3,\"iv\":\"P3M\"}\n\
         {\"id\":4,\"iv\":\"PT36H\"}\n\
         {\"id\":5,\"iv\":null}\n"
    );

    let info = inspect(&input);
    assert_eq!(info.columns[1].ui_type.to_string(), "string");
    assert_eq!(sample_column(&input, 1), texts_with_a_null());
    assert_eq!(sample_column(&parquet_copy(&input), 1), texts_with_a_null());
}

#[test]
fn parquet_interval_parts_are_unsigned_32_bit_counts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide.parquet");
    write_parquet(
        &input,
        PARQUET_INTERVALS,
        &[&[
            Some([0, 0, 3_240_000_000]),
            Some([14, 3, 14_706_789]),
            Some([u32::MAX, u32::MAX, u32::MAX]),
            Some([0, 0, 0]),
        ]],
        None,
    );
    assert_eq!(
        column_texts(&input, "iv"),
        [
            Some("PT900H".to_string()),
            Some("P1Y2M3DT4H5M6.789S".to_string()),
            Some("P357913941Y3M4294967295DT1193H2M47.295S".to_string()),
            Some("PT0S".to_string()),
        ]
    );
}

#[test]
fn parquet_intervals_inside_nested_columns_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    for (column, message) in [
        (
            "payload",
            "message m { required group payload { optional fixed_len_byte_array(12) iv (INTERVAL); } }",
        ),
        (
            "ivs",
            "message m { optional group ivs (LIST) { repeated group list { optional fixed_len_byte_array(12) element (INTERVAL); } } }",
        ),
        (
            "iv",
            "message m { repeated fixed_len_byte_array(12) iv (INTERVAL); }",
        ),
    ] {
        let input = dir.path().join(format!("{column}.parquet"));
        write_parquet(&input, message, &[], None);
        let output = dir.path().join(format!("{column}.jsonl"));
        let options = ConvertOptions {
            to: OutputFormat::Jsonl,
            ..Default::default()
        };
        let error = convert(&input, &output, &options, |_| {}).unwrap_err();
        assert_eq!(error.kind(), "unsupported-parquet-column", "{column}: {error}");
        assert_eq!(
            error.fields(),
            vec![
                ("column", column.to_string()),
                ("datatype", "INTERVAL".to_string()),
            ],
            "{column}"
        );
        let error = iqleb_core::inspect(&input, None).unwrap_err();
        assert_eq!(error.kind(), "unsupported-parquet-column", "{column}: {error}");
    }
}

#[test]
fn several_parquet_intervals_after_a_nested_column_keep_their_months() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("after_a_struct.parquet");
    let pair = StructArray::from(vec![
        (
            Arc::new(Field::new("a", DataType::Int32, true)),
            Arc::new(Int32Array::from(vec![1, 2])) as ArrayRef,
        ),
        (
            Arc::new(Field::new("b", DataType::Int32, true)),
            Arc::new(Int32Array::from(vec![3, 4])) as ArrayRef,
        ),
    ]);
    let batch = RecordBatch::try_new(
        Arc::new(arrow::datatypes::Schema::new(vec![
            Field::new("pair", pair.data_type().clone(), true),
            Field::new("months", DataType::Interval(IntervalUnit::YearMonth), true),
            Field::new("days", DataType::Interval(IntervalUnit::DayTime), false),
        ])),
        vec![
            Arc::new(pair),
            Arc::new(IntervalYearMonthArray::from(vec![Some(14), None])),
            Arc::new(IntervalDayTimeArray::from(vec![
                IntervalDayTime::new(2, 3_000),
                IntervalDayTime::new(0, 129_600_000),
            ])),
        ],
    )
    .unwrap();
    let options = ArrowWriterOptions::new().with_skip_arrow_metadata(true);
    let mut writer =
        ArrowWriter::try_new_with_options(File::create(&input).unwrap(), batch.schema(), options)
            .unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();

    assert_eq!(
        column_texts(&input, "months"),
        owned(&[Some("P1Y2M"), None])
    );
    assert_eq!(
        column_texts(&input, "days"),
        owned(&[Some("P2DT3S"), Some("PT36H")])
    );
}

fn write_fixed_size_binary_intervals(path: &Path) {
    let parquet_schema = Arc::new(
        parse_message_type("message m { optional fixed_len_byte_array(12) iv (INTERVAL); }")
            .unwrap(),
    );
    let values: Vec<Option<Vec<u8>>> = [[12, 0, 0], [0, 0, 3_240_000_000], [1, 2, 3_000]]
        .iter()
        .map(|parts: &[u32; 3]| Some(parts.map(u32::to_le_bytes).concat()))
        .collect();
    let array: ArrayRef = Arc::new(
        FixedSizeBinaryArray::try_from_sparse_iter_with_size(values.into_iter(), 12).unwrap(),
    );
    let schema = Arc::new(Schema::new(vec![Field::new(
        "iv",
        DataType::FixedSizeBinary(12),
        true,
    )]));
    let batch = RecordBatch::try_new(schema, vec![array]).unwrap();
    let options =
        ArrowWriterOptions::new().with_parquet_schema(SchemaDescriptor::new(parquet_schema));
    let mut writer =
        ArrowWriter::try_new_with_options(File::create(path).unwrap(), batch.schema(), options)
            .unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
}

#[test]
fn parquet_interval_written_from_fixed_size_binary_keeps_its_months() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("fixed_size_binary.parquet");
    write_fixed_size_binary_intervals(&input);
    assert_eq!(
        column_texts(&input, "iv"),
        owned(&[Some("P1Y"), Some("PT900H"), Some("P1M2DT3S")])
    );
}

#[test]
fn intervals_an_arrow_schema_records_inside_nested_columns_are_read() {
    use arrow::array::{FixedSizeListArray, LargeListArray, ListArray, MapArray};
    use arrow::buffer::OffsetBuffer;
    let dir = tempfile::tempdir().unwrap();
    let months = || Arc::new(IntervalYearMonthArray::from(vec![14, 3])) as ArrayRef;
    let item = Arc::new(Field::new(
        "item",
        DataType::Interval(IntervalUnit::YearMonth),
        true,
    ));
    let keys = Field::new("keys", DataType::Int32, false);
    let values = Field::new("values", DataType::Interval(IntervalUnit::YearMonth), true);
    let entries = StructArray::from(vec![
        (
            Arc::new(keys),
            Arc::new(Int32Array::from(vec![1, 2])) as ArrayRef,
        ),
        (Arc::new(values), months()),
    ]);
    let entry = Arc::new(Field::new("entries", entries.data_type().clone(), false));
    let columns: Vec<(&str, ArrayRef)> = vec![
        (
            "list",
            Arc::new(ListArray::new(
                item.clone(),
                OffsetBuffer::from_lengths([2]),
                months(),
                None,
            )),
        ),
        (
            "large",
            Arc::new(LargeListArray::new(
                item.clone(),
                OffsetBuffer::from_lengths([2]),
                months(),
                None,
            )),
        ),
        (
            "fixed",
            Arc::new(FixedSizeListArray::new(item, 2, months(), None)),
        ),
        (
            "map",
            Arc::new(MapArray::new(
                entry,
                OffsetBuffer::from_lengths([2]),
                entries,
                None,
                false,
            )),
        ),
    ];
    for (name, column) in columns {
        let input = dir.path().join(format!("{name}.parquet"));
        let batch = RecordBatch::try_from_iter([(name, column)]).unwrap();
        std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();
        let jsonl = std::fs::read_to_string(convert_to(&input, OutputFormat::Jsonl)).unwrap();
        assert!(
            jsonl.contains("1 years 2 mons") && jsonl.contains("0 years 3 mons"),
            "{name}: {jsonl}"
        );
    }
}
