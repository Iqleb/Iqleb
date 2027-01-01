use crate::common;
use crate::common::ipc_file::ipc_file;
use arrow::array::RecordBatch;
use arrow::datatypes::{DataType, Field, Schema};
use common::{convert_to, inspect};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::path::Path;
use std::sync::Arc;

const MILLIS_PER_DAY: i64 = 86_400_000;

fn date64_file(dir: &Path, values: &[i64]) -> std::path::PathBuf {
    let schema = Arc::new(Schema::new(vec![Field::new("ms", DataType::Date64, true)]));
    let batch = RecordBatch::try_new(
        schema,
        vec![Arc::new(arrow::array::Date64Array::from(values.to_vec()))],
    )
    .unwrap();
    let path = dir.join("date64.arrow");
    std::fs::write(&path, ipc_file(&batch)).unwrap();
    path
}

fn parquet_date32(path: &Path) -> Vec<i32> {
    let reader = ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path).unwrap())
        .unwrap()
        .build()
        .unwrap();
    reader
        .flat_map(|batch| {
            let batch = batch.unwrap();
            let column = batch
                .column(0)
                .as_any()
                .downcast_ref::<arrow::array::Date32Array>()
                .unwrap()
                .clone();
            column.values().to_vec()
        })
        .collect()
}

#[test]
fn a_date64_value_with_a_time_of_day_keeps_its_calendar_date() {
    let dir = tempfile::tempdir().unwrap();
    let values = [
        -1,
        -43_200_000,
        -86_400_000,
        -86_400_001,
        43_200_000,
        86_399_999,
    ];
    let arrow = date64_file(dir.path(), &values);

    let csv = std::fs::read_to_string(convert_to(&arrow, OutputFormat::Csv)).unwrap();
    assert_eq!(
        csv.lines().skip(1).collect::<Vec<_>>(),
        [
            "1969-12-31",
            "1969-12-31",
            "1969-12-31",
            "1969-12-30",
            "1970-01-01",
            "1970-01-01"
        ]
    );

    let jsonl = std::fs::read_to_string(convert_to(&arrow, OutputFormat::Jsonl)).unwrap();
    assert_eq!(
        jsonl.lines().collect::<Vec<_>>(),
        [
            r#"{"ms":"1969-12-31"}"#,
            r#"{"ms":"1969-12-31"}"#,
            r#"{"ms":"1969-12-31"}"#,
            r#"{"ms":"1969-12-30"}"#,
            r#"{"ms":"1970-01-01"}"#,
            r#"{"ms":"1970-01-01"}"#
        ]
    );

    assert_eq!(
        parquet_date32(&convert_to(&arrow, OutputFormat::Parquet)),
        [-1, -1, -1, -2, 0, 0]
    );

    let info = inspect(&arrow);
    let stats = &info.columns[0].stats;
    assert_eq!(stats.min.as_deref(), Some("1969-12-30"));
    assert_eq!(stats.max.as_deref(), Some("1970-01-01"));
}

#[test]
fn date64_day_boundaries_floor_to_the_calendar_date() {
    let dir = tempfile::tempdir().unwrap();
    let values = [
        -2 * MILLIS_PER_DAY,
        -MILLIS_PER_DAY - 1,
        -MILLIS_PER_DAY,
        -MILLIS_PER_DAY + 1,
        -1,
        0,
        1,
        MILLIS_PER_DAY - 1,
        MILLIS_PER_DAY,
        MILLIS_PER_DAY + 1,
    ];
    let arrow = date64_file(dir.path(), &values);
    let expected: Vec<i32> = values
        .iter()
        .map(|v| v.div_euclid(MILLIS_PER_DAY) as i32)
        .collect();
    assert_eq!(
        parquet_date32(&convert_to(&arrow, OutputFormat::Parquet)),
        expected
    );
}

#[test]
fn date64_at_the_date32_limits_floors_inside_and_is_refused_outside() {
    let dir = tempfile::tempdir().unwrap();
    let min = i64::from(i32::MIN) * MILLIS_PER_DAY;
    let max = i64::from(i32::MAX) * MILLIS_PER_DAY + MILLIS_PER_DAY - 1;
    let arrow = date64_file(dir.path(), &[min, max]);
    assert_eq!(
        parquet_date32(&convert_to(&arrow, OutputFormat::Parquet)),
        [i32::MIN, i32::MAX]
    );

    for outside in [min - 1, max + 1, i64::MIN, i64::MAX] {
        let arrow = date64_file(dir.path(), &[0, outside]);
        let options = ConvertOptions {
            to: OutputFormat::Parquet,
            ..Default::default()
        };
        let err = convert(&arrow, &dir.path().join("out.parquet"), &options, |_| {}).unwrap_err();
        assert!(
            matches!(&err, IqlebError::TemporalOutOfRange { datatype: "Date64", value, .. } if *value == outside.to_string()),
            "{outside}: {err:?}"
        );
    }
}

fn nested_date64_file(dir: &Path, values: &[i64], with_top: bool) -> std::path::PathBuf {
    use arrow::array::builder::{Date64Builder, ListBuilder, MapBuilder, StringBuilder};
    use arrow::array::{Array, ArrayRef, Date64Array, LargeListArray, ListArray, StructArray};
    use arrow::buffer::OffsetBuffer;
    use arrow::datatypes::Date64Type;

    let rows = values.len();
    let top = Date64Array::from(values.to_vec());
    let list = ListArray::from_iter_primitive::<Date64Type, _, _>(
        values.iter().map(|v| Some(vec![Some(*v), None])),
    );
    let large = LargeListArray::from_iter_primitive::<Date64Type, _, _>(
        values.iter().map(|v| Some(vec![Some(*v)])),
    );
    let mut nested = ListBuilder::new(ListBuilder::new(Date64Builder::new()));
    for v in values {
        nested.values().values().append_value(*v);
        nested.values().append(true);
        nested.append(true);
    }
    let nested = nested.finish();
    let field = Arc::new(Field::new("d", DataType::Date64, true));
    let strukt = StructArray::new(
        vec![field].into(),
        vec![Arc::new(top.clone()) as ArrayRef],
        None,
    );
    let list_of_struct = ListArray::new(
        Arc::new(Field::new("item", strukt.data_type().clone(), true)),
        OffsetBuffer::from_lengths(vec![1; rows]),
        Arc::new(strukt.clone()),
        None,
    );
    let mut map = MapBuilder::new(None, StringBuilder::new(), Date64Builder::new());
    for v in values {
        map.keys().append_value("k");
        map.values().append_value(*v);
        map.append(true).unwrap();
    }
    let mut columns: Vec<(&str, ArrayRef)> = vec![
        ("top", Arc::new(top)),
        ("lst", Arc::new(list)),
        ("large", Arc::new(large)),
        ("nested", Arc::new(nested.slice(0, rows))),
        ("st", Arc::new(strukt)),
        ("ls", Arc::new(list_of_struct)),
        ("mp", Arc::new(map.finish())),
    ];
    if !with_top {
        columns.remove(0);
    }
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let path = dir.join("nested_date64.arrow");
    std::fs::write(&path, ipc_file(&batch)).unwrap();
    path
}

fn leaves(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Array(items) => items.iter().for_each(|v| leaves(v, out)),
        serde_json::Value::Object(fields) => fields.values().for_each(|v| leaves(v, out)),
        serde_json::Value::String(text) => out.push(text.clone()),
        _ => {}
    }
}

#[test]
fn a_nested_date64_leaf_keeps_the_calendar_date_of_its_instant() {
    let dir = tempfile::tempdir().unwrap();
    let values = [
        0,
        -1,
        -MILLIS_PER_DAY - 1,
        MILLIS_PER_DAY - 1,
        -MILLIS_PER_DAY,
        MILLIS_PER_DAY,
        -43_200_000,
        1_700_000_000_123,
        -700_000 * MILLIS_PER_DAY - 1,
        2_000_000 * MILLIS_PER_DAY + MILLIS_PER_DAY - 1,
    ];
    let arrow = nested_date64_file(dir.path(), &values, true);
    let jsonl = std::fs::read_to_string(convert_to(&arrow, OutputFormat::Jsonl)).unwrap();
    let rows: Vec<serde_json::Value> = jsonl
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), values.len());
    for (row, value) in rows.iter().zip(values) {
        let object = row.as_object().unwrap();
        let top = object["top"].as_str().unwrap();
        for (name, cell) in object {
            let mut found = Vec::new();
            leaves(cell, &mut found);
            assert!(!found.is_empty(), "{name}: {value}");
            assert!(found.iter().all(|leaf| leaf == top), "{name}: {value}");
        }
    }
}

#[test]
fn a_nested_date64_leaf_outside_the_date32_range_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let max = i64::from(i32::MAX) * MILLIS_PER_DAY + MILLIS_PER_DAY - 1;
    for outside in [
        i64::from(i32::MIN) * MILLIS_PER_DAY - 1,
        max + 1,
        i64::MIN,
        i64::MAX,
    ] {
        let arrow = nested_date64_file(dir.path(), &[0, outside], false);
        let options = ConvertOptions {
            to: OutputFormat::Parquet,
            ..Default::default()
        };
        let err = convert(&arrow, &dir.path().join("out.parquet"), &options, |_| {}).unwrap_err();
        assert!(
            matches!(err, IqlebError::ValueOutOfRange { .. }),
            "{outside}: {err:?}"
        );
    }
}
