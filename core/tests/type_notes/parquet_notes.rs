use super::support::*;
use crate::common;
use arrow::array::{
    Array, ArrayRef, Date64Array, Decimal128Array, Decimal256Array, DictionaryArray,
    DurationMicrosecondArray, FixedSizeBinaryArray, Float32Array, Int32Array, Int64Array,
    Int8Array, IntervalDayTimeArray, IntervalMonthDayNanoArray, LargeStringArray, ListArray,
    RecordBatch, StringArray, StructArray, Time32MillisecondArray, Time64MicrosecondArray,
    TimestampMicrosecondArray, TimestampMillisecondArray, TimestampSecondArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{
    i256, DataType, Field, Fields, Int32Type, IntervalDayTime, IntervalMonthDayNanoType, SchemaRef,
    TimeUnit,
};
use arrow::ipc::reader::FileReader;
use common::inspect;
use iqleb_core::{NoteKind, OutputFormat};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn arrow_output(path: &Path) -> RecordBatch {
    let reader = FileReader::try_new(File::open(path).unwrap(), None).unwrap();
    let schema: SchemaRef = reader.schema();
    let batches = reader.collect::<Result<Vec<_>, _>>().unwrap();
    arrow::compute::concat_batches(&schema, &batches).unwrap()
}

fn typed_orders(dir: &Path) -> PathBuf {
    let path = dir.join("orders.parquet");
    write_parquet(
        &path,
        &batch(vec![
            (
                "amount",
                Arc::new(
                    Decimal128Array::from(vec![1250, 725])
                        .with_precision_and_scale(10, 2)
                        .unwrap(),
                ),
            ),
            (
                "at",
                Arc::new(
                    TimestampMicrosecondArray::from(vec![
                        1_790_000_000_000_000,
                        1_790_003_600_000_000,
                    ])
                    .with_timezone("UTC"),
                ),
            ),
            (
                "opens",
                Arc::new(Time64MicrosecondArray::from(vec![
                    32_400_000_000,
                    63_000_000_000,
                ])),
            ),
        ]),
    );
    path
}

const ORDERS_TYPES: &str =
    "Changed column types: amount decimal128(10, 2) -> text; opens time64(us) -> text";
const ORDERS_DETAIL: &str = "Lost detail in columns: at timestamp tz=UTC -> naive (UTC instants)";

#[test]
fn parquet_to_parquet_notes_decimal_time_zone_and_time_of_day_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = typed_orders(dir.path());

    let (report, output) = convert_report(&input, OutputFormat::Parquet);
    assert_notes(
        &report,
        &[
            (NoteKind::TypeNormalized, ORDERS_TYPES, &["amount", "opens"]),
            (NoteKind::ValueDetailLost, ORDERS_DETAIL, &["at"]),
        ],
    );

    let out = parquet_output(&output);
    assert_eq!(type_of(&out, "amount"), DataType::Utf8);
    assert_eq!(
        type_of(&out, "at"),
        DataType::Timestamp(TimeUnit::Microsecond, None)
    );
    assert_eq!(type_of(&out, "opens"), DataType::Utf8);

    let info = inspect(&input);
    assert_eq!(info.notes, [ORDERS_TYPES, ORDERS_DETAIL]);
    assert_eq!(info.note_details, report.note_details);
}

#[test]
fn parquet_to_arrow_notes_nanosecond_truncation_and_time_zone_without_changing_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = typed_timestamps(dir.path());

    let (report, output) = convert_report(&input, OutputFormat::Arrow);
    assert_notes(
        &report,
        &[(
            NoteKind::ValueDetailLost,
            "Lost detail in columns: ts_ns ns -> us (truncated); \
ny timestamp tz=America/New_York -> naive (UTC instants)",
            &["ts_ns", "ny"],
        )],
    );

    let out = arrow_output(&output);
    let micros = |column: &str| {
        out.column_by_name(column)
            .unwrap()
            .as_any()
            .downcast_ref::<TimestampMicrosecondArray>()
            .unwrap()
            .values()
            .to_vec()
    };
    assert_eq!(micros("ts_ns"), [0, 1_695_463_200_000_000]);
    assert_eq!(micros("ny"), [0, 1_695_463_200_000_000]);
    assert_eq!(
        type_of(&out, "ny"),
        DataType::Timestamp(TimeUnit::Microsecond, None)
    );
}

#[test]
fn arrow_to_parquet_notes_duration_interval_time_decimal256_float32_and_fixed_binary() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("typed.arrow");
    write_arrow(
        &input,
        &batch(vec![
            (
                "d",
                Arc::new(DurationMicrosecondArray::from(vec![90_000_000])),
            ),
            (
                "iv",
                Arc::new(IntervalMonthDayNanoArray::from(vec![
                    IntervalMonthDayNanoType::make_value(1, 2, 3_000_000),
                ])),
            ),
            (
                "t32",
                Arc::new(Time32MillisecondArray::from(vec![32_400_000])),
            ),
            (
                "big",
                Arc::new(
                    Decimal256Array::from(vec![i256::from_i128(12_345)])
                        .with_precision_and_scale(40, 3)
                        .unwrap(),
                ),
            ),
            ("ratio", Arc::new(Float32Array::from(vec![0.1]))),
            (
                "id",
                Arc::new(FixedSizeBinaryArray::try_from_iter(std::iter::once([7u8; 16])).unwrap()),
            ),
        ]),
    );

    let (report, output) = convert_report(&input, OutputFormat::Parquet);
    assert_type_note(
        &report,
        "Changed column types: d duration(us) -> ISO 8601 text; iv interval -> ISO 8601 text; \
t32 time32(ms) -> text; big decimal256(40, 3) -> text; ratio float32 -> float64; \
id fixed_size_binary(16) -> binary",
        &["d", "iv", "t32", "big", "ratio", "id"],
    );
    let out = parquet_output(&output);
    assert_eq!(type_of(&out, "big"), DataType::Utf8);
    assert_eq!(type_of(&out, "ratio"), DataType::Float64);
    assert_eq!(type_of(&out, "id"), DataType::Binary);
}

#[test]
fn nested_columns_that_fall_back_to_json_text_name_the_leaf_that_forced_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("nested.arrow");
    let price = || {
        Arc::new(
            Decimal128Array::from(vec![150, 225])
                .with_precision_and_scale(10, 2)
                .unwrap(),
        ) as ArrayRef
    };
    let list = |values: ArrayRef| {
        let field = Arc::new(Field::new("item", values.data_type().clone(), true));
        Arc::new(ListArray::new(
            field,
            OffsetBuffer::from_lengths([2]),
            values,
            None,
        )) as ArrayRef
    };
    let item = StructArray::new(
        Fields::from(vec![
            Field::new("sku", DataType::Utf8, true),
            Field::new("price", DataType::Decimal128(10, 2), true),
        ]),
        vec![
            Arc::new(StringArray::from(vec!["A1"])) as ArrayRef,
            price().slice(0, 1),
        ],
        None,
    );
    let tags: DictionaryArray<Int32Type> = vec!["red", "blue"].into_iter().collect();
    write_arrow(
        &input,
        &batch(vec![
            ("prices", list(price())),
            ("item", Arc::new(item)),
            ("tags", list(Arc::new(tags))),
            ("qty", list(Arc::new(Int32Array::from(vec![1, 2])))),
            (
                "shares",
                list(Arc::new(Float32Array::from(vec![0.5, 0.25]))),
            ),
        ]),
    );

    let (report, output) = convert_report(&input, OutputFormat::Parquet);
    assert_type_note(
        &report,
        "Changed column types: prices nested -> JSON text (decimal128(10, 2)); \
item nested -> JSON text (decimal128(10, 2)); tags nested -> JSON text (dictionary); \
shares nested leaves float32 -> float64",
        &["prices", "item", "tags", "shares"],
    );
    let out = parquet_output(&output);
    assert_eq!(type_of(&out, "prices"), DataType::Utf8);
    assert_eq!(type_of(&out, "tags"), DataType::Utf8);
    assert!(matches!(type_of(&out, "qty"), DataType::List(_)));
    assert!(matches!(type_of(&out, "shares"), DataType::List(_)));
}

#[test]
fn lossless_normalization_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let columns = || {
        batch(vec![
            ("small", Arc::new(Int8Array::from(vec![7])) as ArrayRef),
            ("wide", Arc::new(Int64Array::from(vec![7]))),
            ("big_text", Arc::new(LargeStringArray::from(vec!["x"]))),
            ("day", Arc::new(Date64Array::from(vec![86_400_000]))),
            (
                "label",
                Arc::new(
                    vec!["a"]
                        .into_iter()
                        .collect::<DictionaryArray<Int32Type>>(),
                ),
            ),
            (
                "secs",
                Arc::new(TimestampSecondArray::from(vec![1_790_000_000])),
            ),
            (
                "millis",
                Arc::new(TimestampMillisecondArray::from(vec![1_790_000_000_000])),
            ),
            (
                "micros",
                Arc::new(TimestampMicrosecondArray::from(vec![1_790_000_000_000_000])),
            ),
        ])
    };
    let parquet = dir.path().join("plain.parquet");
    write_parquet(&parquet, &columns());
    let arrow = dir.path().join("plain.arrow");
    write_arrow(&arrow, &columns());

    for (input, targets) in [
        (
            parquet,
            [
                OutputFormat::Parquet,
                OutputFormat::Arrow,
                OutputFormat::Csv,
            ],
        ),
        (
            arrow,
            [
                OutputFormat::Parquet,
                OutputFormat::Csv,
                OutputFormat::Jsonl,
            ],
        ),
    ] {
        for to in targets {
            let (report, _) = convert_report(&input, to);
            assert!(
                report.notes.is_empty(),
                "{input:?} -> {to:?}: {:?}",
                report.notes
            );
            assert!(report.note_details.is_empty());
        }
    }
}

#[test]
fn a_wide_schema_lists_a_dozen_columns_and_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..14).map(|i| format!("f{i:02}")).collect();
    let input = dir.path().join("wide.arrow");
    write_arrow(
        &input,
        &RecordBatch::try_from_iter(names.iter().map(|name| {
            (
                name.as_str(),
                Arc::new(Float32Array::from(vec![1.5])) as ArrayRef,
            )
        }))
        .unwrap(),
    );

    let (report, _) = convert_report(&input, OutputFormat::Parquet);
    let listed = names[..12]
        .iter()
        .map(|name| format!("{name} float32 -> float64"))
        .collect::<Vec<_>>()
        .join("; ");
    assert_eq!(
        report.notes,
        [format!("Changed column types: {listed}; and 2 more")]
    );
    assert_eq!(report.note_details[0].columns, names);
}

fn noted(columns: Vec<(&str, ArrayRef)>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noted.parquet");
    write_parquet(&path, &batch(columns));
    let (report, _) = convert_report(&path, OutputFormat::Parquet);
    report.notes.join("\n")
}

fn inside_struct(name: &str, array: ArrayRef) -> ArrayRef {
    let field = Arc::new(Field::new(name, array.data_type().clone(), true));
    Arc::new(StructArray::from(vec![(field, array)]))
}

#[test]
fn a_nanosecond_timestamp_inside_a_struct_is_noted_beside_its_neighbours() {
    let times: ArrayRef = Arc::new(arrow::array::TimestampNanosecondArray::from(vec![1]));
    let floats: ArrayRef = Arc::new(Float32Array::from(vec![1.5]));
    let notes = noted(vec![
        ("when", inside_struct("at", times)),
        ("ratio", inside_struct("of", floats)),
    ]);
    assert!(notes.contains("when nested leaves ns -> us"), "{notes}");
    assert!(
        notes.contains("ratio nested leaves float32 -> float64"),
        "{notes}"
    );
}

#[test]
fn narrow_decimals_and_half_floats_are_named_by_their_own_types() {
    let decimal: ArrayRef = Arc::new(
        arrow::array::Decimal64Array::from(vec![1250])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    );
    let half = arrow::compute::cast(&Float32Array::from(vec![1.5]), &DataType::Float16).unwrap();
    let notes = noted(vec![("amount", decimal), ("ratio", half)]);
    assert!(notes.contains("amount decimal64(10, 2) -> text"), "{notes}");
    assert!(notes.contains("ratio float16 -> float64"), "{notes}");
}

#[test]
fn a_large_list_view_recorded_by_the_writer_is_read_as_a_list_with_no_note() {
    use arrow::array::LargeListViewArray;
    use arrow::buffer::ScalarBuffer;
    let item = Arc::new(Field::new("item", DataType::Int32, true));
    let views: ArrayRef = Arc::new(LargeListViewArray::new(
        item,
        ScalarBuffer::from(vec![0i64]),
        ScalarBuffer::from(vec![2i64]),
        Arc::new(Int32Array::from(vec![1, 2])),
        None,
    ));
    let notes = noted(vec![("seen", views)]);
    assert!(notes.is_empty(), "{notes}");
}

#[test]
fn dictionaries_inside_nested_columns_are_read_as_their_values() {
    use arrow::array::{FixedSizeListArray, LargeListArray, MapArray};
    let words = || -> ArrayRef {
        Arc::new(
            vec!["a", "b"]
                .into_iter()
                .collect::<DictionaryArray<Int32Type>>(),
        )
    };
    let item = Arc::new(Field::new("item", words().data_type().clone(), true));
    let list: ArrayRef = Arc::new(ListArray::new(
        item.clone(),
        OffsetBuffer::from_lengths([2]),
        words(),
        None,
    ));
    let large: ArrayRef = Arc::new(LargeListArray::new(
        item.clone(),
        OffsetBuffer::from_lengths([2]),
        words(),
        None,
    ));
    let fixed: ArrayRef = Arc::new(FixedSizeListArray::new(item, 2, words(), None));
    let entries = StructArray::from(vec![
        (
            Arc::new(Field::new("keys", DataType::Int32, false)),
            Arc::new(Int32Array::from(vec![1, 2])) as ArrayRef,
        ),
        (
            Arc::new(Field::new("values", words().data_type().clone(), true)),
            words(),
        ),
    ]);
    let entry = Arc::new(Field::new("entries", entries.data_type().clone(), false));
    let map: ArrayRef = Arc::new(MapArray::new(
        entry,
        OffsetBuffer::from_lengths([2]),
        entries,
        None,
        false,
    ));
    for (name, column) in [
        ("list", list),
        ("large", large),
        ("fixed", fixed),
        ("map", map),
        ("record", inside_struct("word", words())),
    ] {
        for beside_interval in [false, true] {
            let mut columns = vec![(name, column.clone())];
            if beside_interval {
                let span =
                    IntervalDayTimeArray::from(vec![IntervalDayTime::new(1, 0); column.len()]);
                columns.push(("span", Arc::new(span) as ArrayRef));
            }
            let notes = noted(columns);
            assert!(!notes.contains("JSON"), "{name}: {notes}");
        }
    }
}

fn decimals() -> ArrayRef {
    Arc::new(
        Decimal128Array::from(vec![125, 250])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    )
}

fn runs_of(values: ArrayRef) -> ArrayRef {
    Arc::new(
        arrow::array::RunArray::<Int32Type>::try_new(&Int32Array::from(vec![1, 2]), &values)
            .unwrap(),
    )
}

#[test]
fn a_large_list_view_of_decimals_is_named_with_its_items_in_the_fallback_note() {
    use arrow::array::LargeListViewArray;
    use arrow::buffer::ScalarBuffer;
    let item = Arc::new(Field::new("item", decimals().data_type().clone(), true));
    let views: ArrayRef = Arc::new(LargeListViewArray::new(
        item,
        ScalarBuffer::from(vec![0i64]),
        ScalarBuffer::from(vec![2i64]),
        decimals(),
        None,
    ));
    let notes = noted(vec![("seen", views)]);
    assert!(notes.contains("list view, decimal128(10, 2)"), "{notes}");
}

#[test]
fn arrow_dictionary_and_run_end_columns_are_noted_by_their_value_types() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("encoded.arrow");
    let dictionary: ArrayRef = Arc::new(DictionaryArray::new(
        Int32Array::from(vec![0, 1]),
        decimals(),
    ));
    write_arrow(
        &path,
        &batch(vec![
            ("keyed", dictionary),
            ("repeated", runs_of(decimals())),
            ("record", inside_struct("of", runs_of(decimals()))),
        ]),
    );
    let (report, _) = convert_report(&path, OutputFormat::Csv);
    let notes = report.notes.join("\n");
    assert!(notes.contains("keyed decimal128(10, 2) -> text"), "{notes}");
    assert!(
        notes.contains("repeated decimal128(10, 2) -> text"),
        "{notes}"
    );
    assert!(notes.contains("run-end encoded"), "{notes}");
}

#[test]
fn every_nested_and_top_level_leaf_converts_to_its_normalized_type() {
    use arrow::array::{BinaryViewArray, LargeBinaryArray, NullArray, StringViewArray};
    let bytes: &[u8] = b"abcd";
    let half = arrow::compute::cast(&Float32Array::from(vec![1.5]), &DataType::Float16).unwrap();
    let leaves: Vec<(&str, ArrayRef, DataType)> = vec![
        ("half", half, DataType::Float64),
        (
            "single",
            Arc::new(Float32Array::from(vec![1.5])),
            DataType::Float64,
        ),
        (
            "large",
            Arc::new(LargeStringArray::from(vec!["a"])),
            DataType::Utf8,
        ),
        (
            "view",
            Arc::new(StringViewArray::from(vec!["a"])),
            DataType::Utf8,
        ),
        (
            "day",
            Arc::new(Date64Array::from(vec![86_400_000])),
            DataType::Date32,
        ),
        (
            "large_bytes",
            Arc::new(LargeBinaryArray::from_vec(vec![bytes])),
            DataType::Binary,
        ),
        (
            "view_bytes",
            Arc::new(BinaryViewArray::from(vec![bytes])),
            DataType::Binary,
        ),
        (
            "fixed_bytes",
            Arc::new(FixedSizeBinaryArray::try_from_iter([bytes].into_iter()).unwrap()),
            DataType::Binary,
        ),
        ("nothing", Arc::new(NullArray::new(1)), DataType::Utf8),
    ];
    let columns = leaves
        .iter()
        .flat_map(|(name, array, _)| {
            [
                (name.to_string(), array.clone()),
                (format!("in_{name}"), inside_struct(name, array.clone())),
            ]
        })
        .collect::<Vec<_>>();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("leaves.parquet");
    let nullable = columns
        .iter()
        .map(|(name, array)| (name.as_str(), array.clone(), true));
    write_parquet(
        &path,
        &RecordBatch::try_from_iter_with_nullable(nullable).unwrap(),
    );
    let (_, output) = convert_report(&path, OutputFormat::Arrow);
    let schema = arrow_output(&output).schema();
    for (name, _, expected) in &leaves {
        assert_eq!(
            schema.field_with_name(name).unwrap().data_type(),
            expected,
            "{name}"
        );
        let nested = schema.field_with_name(&format!("in_{name}")).unwrap();
        let DataType::Struct(fields) = nested.data_type() else {
            panic!("in_{name} is {}", nested.data_type());
        };
        assert_eq!(fields[0].data_type(), expected, "in_{name}");
    }
}
