use super::support::*;
use crate::common;
use arrow::array::{Int32Array, Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use common::convert_to;
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::sync::Arc;

fn required_schema(narrow: bool) -> Arc<Schema> {
    let integer = if narrow {
        DataType::Int32
    } else {
        DataType::Int64
    };
    let extension = narrow.then_some(("ARROW:extension:name", "example.small"));
    let tagged = |unit: &'static str| {
        metadata(&[("unit", unit)])
            .into_iter()
            .chain(extension.map(|(key, value)| (key.to_string(), value.to_string())))
            .collect()
    };
    let record = DataType::Struct(
        vec![
            Field::new("count", DataType::Int64, false)
                .with_metadata(metadata(&[("unit", "items")])),
            Field::new("side", DataType::Utf8, true),
            Field::new("level", integer.clone(), false).with_metadata(tagged("steps")),
        ]
        .into(),
    );
    Arc::new(Schema::new_with_metadata(
        vec![
            Field::new("id", DataType::Int64, false)
                .with_metadata(metadata(&[("meaning", "primary key")])),
            Field::new("record", record, false),
            Field::new("small", integer, false).with_metadata(tagged("pieces")),
            Field::new("optional", DataType::Int64, true),
        ],
        metadata(&[("dataset", "orders")]),
    ))
}

pub(crate) fn required_source_schema() -> Arc<Schema> {
    required_schema(true)
}

pub(crate) fn required_expected_schema() -> Arc<Schema> {
    required_schema(false)
}

pub(crate) fn required_batches() -> Vec<RecordBatch> {
    let schema = required_source_schema();
    let record_type = schema.field(1).data_type().clone();
    let DataType::Struct(children) = record_type else {
        unreachable!()
    };
    [(1i64, 0i32), (4, 3)]
        .into_iter()
        .map(|(first, small_first)| {
            let count = Arc::new(Int64Array::from(vec![
                first * 7,
                first * 7 + 1,
                first * 7 + 2,
            ]));
            let side = Arc::new(StringArray::from(vec![Some("a"), None, Some("c")]));
            let level = Arc::new(Int32Array::from(vec![5, 6, 7]));
            let record =
                arrow::array::StructArray::new(children.clone(), vec![count, side, level], None);
            RecordBatch::try_new(
                schema.clone(),
                vec![
                    Arc::new(Int64Array::from(vec![first, first + 1, first + 2])),
                    Arc::new(record),
                    Arc::new(Int32Array::from(vec![
                        small_first,
                        small_first + 1,
                        small_first + 2,
                    ])),
                    Arc::new(Int64Array::from(vec![Some(1), None, Some(3)])),
                ],
            )
            .unwrap()
        })
        .collect()
}

pub(crate) fn assert_schema_preserved(actual: &Schema) {
    assert_eq!(actual, required_expected_schema().as_ref());
}

#[test]
fn arrow_to_parquet_keeps_required_fields_and_metadata_across_batches() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("required.arrow");
    let batches = required_batches();
    let mut writer =
        FileWriter::try_new(std::fs::File::create(&path).unwrap(), &batches[0].schema()).unwrap();
    batches
        .iter()
        .for_each(|batch| writer.write(batch).unwrap());
    writer.finish().unwrap();

    let parquet = convert_to(&path, OutputFormat::Parquet);

    let reader =
        ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(&parquet).unwrap()).unwrap();
    assert_schema_preserved(reader.schema());
    let ids: Vec<i64> = reader
        .build()
        .unwrap()
        .flat_map(|batch| {
            let batch = batch.unwrap();
            batch
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .unwrap()
                .values()
                .to_vec()
        })
        .collect();
    assert_eq!(ids, vec![1, 2, 3, 4, 5, 6]);
}
