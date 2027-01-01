use crate::common::arrow_fixtures::{parquet_batch as read_parquet, write_parquet};
use arrow::array::{
    Array, ArrayRef, BinaryArray, BooleanArray, Date32Array, Decimal128Array, Decimal256Array,
    Float32Array, Float64Array, Int32Array, Int64Array, Int64Builder, LargeStringArray,
    ListBuilder, MapBuilder, MapFieldNames, RecordBatch, StringArray, StringBuilder, StructArray,
    TimestampMicrosecondArray, TimestampNanosecondArray, UInt64Array,
};
use arrow::datatypes::{i256, DataType, Field, Schema, TimeUnit};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn read_arrow(path: &Path) -> RecordBatch {
    let reader = arrow::ipc::reader::FileReader::try_new(File::open(path).unwrap(), None).unwrap();
    let batches: Vec<_> = reader.map(Result::unwrap).collect();
    arrow::compute::concat_batches(&batches[0].schema(), &batches).unwrap()
}

fn column(name: &str, array: ArrayRef) -> (Arc<Field>, ArrayRef) {
    (
        Arc::new(Field::new(name, array.data_type().clone(), true)),
        array,
    )
}

fn fixture() -> RecordBatch {
    let mut lists = ListBuilder::new(Int64Builder::new());
    lists.append_value([Some(1), None, Some(i64::MAX)]);
    lists.append_null();
    lists.append_value([]);
    lists.append_value([Some(i64::MIN)]);
    let mut maps = MapBuilder::new(
        Some(MapFieldNames {
            entry: "entries".into(),
            key: "key".into(),
            value: "value".into(),
        }),
        StringBuilder::new(),
        Int64Builder::new(),
    );
    maps.keys().append_value("a");
    maps.values().append_value(1);
    maps.append(true).unwrap();
    maps.append(false).unwrap();
    maps.append(true).unwrap();
    maps.keys().append_value("é");
    maps.values().append_null();
    maps.append(true).unwrap();
    let inner = Arc::new(Field::new("n", DataType::Int32, true));
    let record = StructArray::new(
        vec![inner].into(),
        vec![Arc::new(Int32Array::from(vec![Some(7), None, Some(-1), Some(0)])) as ArrayRef],
        Some(vec![true, true, false, true].into()),
    );
    let columns = vec![
        column(
            "big_unsigned",
            Arc::new(UInt64Array::from(vec![
                Some(u64::MAX),
                Some(0),
                None,
                Some(1 << 63),
            ])),
        ),
        column(
            "big_signed",
            Arc::new(Int64Array::from(vec![
                Some(i64::MIN),
                Some(i64::MAX),
                None,
                Some(-1),
            ])),
        ),
        column(
            "decimal",
            Arc::new(
                Decimal128Array::from(vec![Some(12345), Some(-1), None, Some(i128::MAX / 10)])
                    .with_precision_and_scale(38, 4)
                    .unwrap(),
            ),
        ),
        column(
            "wide_decimal",
            Arc::new(
                Decimal256Array::from(vec![
                    Some(i256::from_i128(5)),
                    None,
                    Some(i256::MAX),
                    Some(i256::MIN),
                ])
                .with_precision_and_scale(76, 10)
                .unwrap(),
            ),
        ),
        column(
            "instant",
            Arc::new(
                TimestampMicrosecondArray::from(vec![Some(0), Some(-1), None, Some(i64::MAX / 2)])
                    .with_timezone("UTC"),
            ),
        ),
        column(
            "nanos",
            Arc::new(TimestampNanosecondArray::from(vec![
                Some(1),
                Some(2),
                Some(3),
                None,
            ])),
        ),
        column(
            "day",
            Arc::new(Date32Array::from(vec![
                Some(0),
                Some(-719_162),
                None,
                Some(2_932_896),
            ])),
        ),
        column(
            "bytes",
            Arc::new(BinaryArray::from_opt_vec(vec![
                Some(&b"\x00\xff"[..]),
                Some(b""),
                None,
                Some(b"abc"),
            ])),
        ),
        column(
            "text",
            Arc::new(StringArray::from(vec![
                Some("héllo 🌍"),
                Some(""),
                None,
                Some("日本語"),
            ])),
        ),
        column(
            "wide_text",
            Arc::new(LargeStringArray::from(vec![
                Some("a"),
                Some(""),
                None,
                Some("b"),
            ])),
        ),
        column(
            "float",
            Arc::new(Float64Array::from(vec![
                Some(f64::NAN),
                Some(-0.0),
                None,
                Some(f64::INFINITY),
            ])),
        ),
        column(
            "single",
            Arc::new(Float32Array::from(vec![
                Some(0.0),
                Some(f32::NAN),
                None,
                Some(-f32::INFINITY),
            ])),
        ),
        column(
            "flag",
            Arc::new(BooleanArray::from(vec![
                Some(true),
                Some(false),
                None,
                Some(true),
            ])),
        ),
        column("list", Arc::new(lists.finish()) as ArrayRef),
        column("map", Arc::new(maps.finish()) as ArrayRef),
        column("record", Arc::new(record) as ArrayRef),
    ];
    let (fields, arrays): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
    RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays).unwrap()
}

fn verified(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        verify_values: true,
        ..Default::default()
    }
}

#[test]
fn hard_values_survive_parquet_and_arrow_outputs_under_values_verification() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    let expected = fixture();
    write_parquet(&input, &expected);
    for (name, to) in [
        ("out.parquet", OutputFormat::Parquet),
        ("out.arrow", OutputFormat::Arrow),
    ] {
        let output = dir.path().join(name);
        let report = convert(&input, &output, &verified(to), |_| {}).unwrap();
        assert_eq!(report.verification, Some("values"), "{name}");
        assert_eq!(report.rows, 4, "{name}");
        let actual = if to == OutputFormat::Parquet {
            read_parquet(&output)
        } else {
            read_arrow(&output)
        };
        assert_eq!(actual.num_columns(), expected.num_columns(), "{name}");
        for (index, field) in expected.schema().fields().iter().enumerate() {
            let before = expected.column(index);
            let after = actual.column(index);
            let label = format!("{name} {}", field.name());
            if field.name() == "decimal" {
                let text = after.as_any().downcast_ref::<StringArray>().unwrap();
                assert_eq!(text.value(0), "1.2345", "{label}");
                assert_eq!(text.value(1), "-0.0001", "{label}");
                assert!(text.is_null(2), "{label}");
                assert_eq!(
                    text.value(3),
                    "1701411834604692317316873037158841.0572",
                    "{label}"
                );
            } else if field.name() == "wide_decimal" {
                let text = after.as_any().downcast_ref::<StringArray>().unwrap();
                assert_eq!(text.value(0), "0.0000000005", "{label}");
                assert!(text.is_null(1), "{label}");
            } else if before.data_type() == after.data_type() {
                assert_eq!(after.to_data(), before.to_data(), "{label}");
            } else {
                let cast = arrow::compute::cast(before, after.data_type()).unwrap();
                assert_eq!(after.to_data(), cast.to_data(), "{label}");
            }
        }
    }
}

#[test]
fn text_inputs_convert_under_values_verification() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "id,name,when,amount\n1,Ada,2024-01-02 03:04:05,1.5\n2,,2024-01-03 00:00:00,\n3,\"x,y\",,3\n").unwrap();
    for (name, to) in [
        ("out.parquet", OutputFormat::Parquet),
        ("out.arrow", OutputFormat::Arrow),
    ] {
        let output = dir.path().join(name);
        let report = convert(&input, &output, &verified(to), |_| {}).unwrap();
        assert_eq!(report.verification, Some("values"));
        assert_eq!(report.rows, 3);
    }
}

#[test]
fn more_rows_than_the_digest_keeps_individually_still_verify() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.parquet");
    let rows = 300_000i64;
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new(
            "when",
            DataType::Timestamp(TimeUnit::Millisecond, None),
            true,
        ),
    ]));
    let batch = RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from_iter_values(0..rows)),
            Arc::new(arrow::array::TimestampMillisecondArray::from_iter(
                (0..rows).map(|i| (i % 7 != 0).then_some(i * 1_000)),
            )),
        ],
    )
    .unwrap();
    write_parquet(&input, &batch);
    let output = dir.path().join("big.arrow");
    let report = convert(&input, &output, &verified(OutputFormat::Arrow), |_| {}).unwrap();
    assert_eq!(report.rows, rows as u64);
}

#[test]
fn other_targets_refuse_values_verification_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    write_parquet(&input, &fixture());
    for to in [
        OutputFormat::Csv,
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Xlsx,
        OutputFormat::Ods,
    ] {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let error = convert(&input, &output, &verified(to), |_| {}).unwrap_err();
        assert!(
            matches!(&error, IqlebError::VerifyImageMismatch { level, .. } if level == "values"),
            "{to:?}: {error}"
        );
        assert!(
            error.to_string().contains("Parquet and Arrow IPC"),
            "{error}"
        );
        assert!(!output.exists(), "{to:?}");
    }
}

#[test]
fn counts_only_conversions_report_no_value_verification() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    write_parquet(&input, &fixture());
    let report = convert(
        &input,
        &dir.path().join("out.parquet"),
        &ConvertOptions::default(),
        |_| {},
    )
    .unwrap();
    assert_eq!(report.verification, None);
}
