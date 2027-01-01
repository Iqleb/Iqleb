use super::support::*;
use super::*;

#[test]
fn text_and_binary_widths_share_one_logical_type_but_nullability_does_not() {
    use arrow::array::{BinaryViewArray, LargeBinaryArray, StringViewArray};
    let text: Vec<ArrayRef> = vec![
        Arc::new(StringArray::from(vec!["a", "b"])),
        Arc::new(arrow::array::LargeStringArray::from(vec!["a", "b"])),
        Arc::new(StringViewArray::from(vec!["a", "b"])),
    ];
    let binary: Vec<ArrayRef> = vec![
        Arc::new(arrow::array::BinaryArray::from_vec(vec![b"a", b"b"])),
        Arc::new(LargeBinaryArray::from_vec(vec![b"a", b"b"])),
        Arc::new(BinaryViewArray::from_iter_values([b"a", b"b"])),
    ];
    for family in [text, binary] {
        let first = digest_of(family[0].clone(), true);
        for other in &family[1..] {
            assert_eq!(
                super::first_difference(&first, &digest_of(other.clone(), true)),
                None
            );
        }
        let required = digest_of(family[0].clone(), false);
        assert!(super::first_difference(&first, &required).is_some());
    }
    assert!(differs(
        Arc::new(StringArray::from(vec!["a", "b"])),
        Arc::new(arrow::array::BinaryArray::from_vec(vec![b"a", b"b"]))
    ));
}

#[test]
fn unsupported_types_are_refused_not_ignored() {
    let schema = Arc::new(Schema::new(vec![Field::new(
        "d",
        DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8)),
        true,
    )]));
    let error = super::ValueDigest::new(&schema, Path::new("o.parquet"))
        .err()
        .unwrap();
    assert!(error.to_string().contains("column 'd'"), "{error}");
    assert!(error.to_string().contains("cannot compare"), "{error}");
}

#[test]
fn every_value_type_is_part_of_the_digest() {
    use arrow::array::*;
    use arrow::datatypes::*;
    type F16 = <Float16Type as ArrowPrimitiveType>::Native;
    macro_rules! counted {
        ($array:ident) => {
            Arc::new($array::from(vec![1, 2, 3]))
        };
    }
    let columns: Vec<(&str, ArrayRef)> = vec![
        (
            "bool",
            Arc::new(BooleanArray::from(vec![true, false, true])),
        ),
        ("i8", counted!(Int8Array)),
        ("i16", counted!(Int16Array)),
        ("i32", counted!(Int32Array)),
        ("i64", counted!(Int64Array)),
        ("u8", counted!(UInt8Array)),
        ("u16", counted!(UInt16Array)),
        ("u32", counted!(UInt32Array)),
        ("u64", counted!(UInt64Array)),
        (
            "f16",
            Arc::new(Float16Array::from(vec![
                F16::from_f32(1.0),
                F16::from_f32(2.0),
                F16::NAN,
            ])),
        ),
        (
            "f32",
            Arc::new(Float32Array::from(vec![1.0, 2.0, f32::NAN])),
        ),
        (
            "f64",
            Arc::new(Float64Array::from(vec![1.0, 2.0, f64::NAN])),
        ),
        ("d32", counted!(Date32Array)),
        ("d64", counted!(Date64Array)),
        ("t32s", counted!(Time32SecondArray)),
        ("t32ms", counted!(Time32MillisecondArray)),
        ("t64us", counted!(Time64MicrosecondArray)),
        ("t64ns", counted!(Time64NanosecondArray)),
        ("ts_s", counted!(TimestampSecondArray)),
        ("ts_ms", counted!(TimestampMillisecondArray)),
        ("ts_us", counted!(TimestampMicrosecondArray)),
        ("ts_ns", counted!(TimestampNanosecondArray)),
        ("du_s", counted!(DurationSecondArray)),
        ("du_ms", counted!(DurationMillisecondArray)),
        ("du_us", counted!(DurationMicrosecondArray)),
        ("du_ns", counted!(DurationNanosecondArray)),
        ("iv_ym", counted!(IntervalYearMonthArray)),
        (
            "iv_dt_days",
            Arc::new(IntervalDayTimeArray::from(vec![
                IntervalDayTime::new(1, 5),
                IntervalDayTime::new(2, 5),
                IntervalDayTime::new(3, 5),
            ])),
        ),
        (
            "iv_dt_ms",
            Arc::new(IntervalDayTimeArray::from(vec![
                IntervalDayTime::new(5, 1),
                IntervalDayTime::new(5, 2),
                IntervalDayTime::new(5, 3),
            ])),
        ),
        (
            "iv_mdn_months",
            Arc::new(IntervalMonthDayNanoArray::from(vec![
                IntervalMonthDayNano::new(1, 5, 5),
                IntervalMonthDayNano::new(2, 5, 5),
                IntervalMonthDayNano::new(3, 5, 5),
            ])),
        ),
        (
            "iv_mdn_days",
            Arc::new(IntervalMonthDayNanoArray::from(vec![
                IntervalMonthDayNano::new(5, 1, 5),
                IntervalMonthDayNano::new(5, 2, 5),
                IntervalMonthDayNano::new(5, 3, 5),
            ])),
        ),
        (
            "iv_mdn_nanos",
            Arc::new(IntervalMonthDayNanoArray::from(vec![
                IntervalMonthDayNano::new(5, 5, 1),
                IntervalMonthDayNano::new(5, 5, 2),
                IntervalMonthDayNano::new(5, 5, 3),
            ])),
        ),
        (
            "dec32",
            Arc::new(
                Decimal32Array::from(vec![1, 2, 3])
                    .with_precision_and_scale(9, 2)
                    .unwrap(),
            ),
        ),
        (
            "dec64",
            Arc::new(
                Decimal64Array::from(vec![1, 2, 3])
                    .with_precision_and_scale(18, 2)
                    .unwrap(),
            ),
        ),
        (
            "dec128",
            Arc::new(
                Decimal128Array::from(vec![1, 2, 3])
                    .with_precision_and_scale(10, 2)
                    .unwrap(),
            ),
        ),
        (
            "dec256",
            Arc::new(
                Decimal256Array::from(vec![
                    i256::from_i128(1),
                    i256::from_i128(2),
                    i256::from_i128(3),
                ])
                .with_precision_and_scale(40, 2)
                .unwrap(),
            ),
        ),
        ("utf8", Arc::new(StringArray::from(vec!["a", "b", "c"]))),
        (
            "large_utf8",
            Arc::new(LargeStringArray::from(vec!["a", "b", "c"])),
        ),
        (
            "utf8_view",
            Arc::new(StringViewArray::from(vec!["a", "b", "c"])),
        ),
        (
            "bin",
            Arc::new(BinaryArray::from_vec(vec![b"a", b"b", b"c"])),
        ),
        (
            "large_bin",
            Arc::new(LargeBinaryArray::from_vec(vec![b"a", b"b", b"c"])),
        ),
        (
            "bin_view",
            Arc::new(BinaryViewArray::from_iter_values([b"a", b"b", b"c"])),
        ),
        (
            "fixed_bin",
            Arc::new(
                FixedSizeBinaryArray::try_from_iter(vec![b"a", b"b", b"c"].into_iter()).unwrap(),
            ),
        ),
        (
            "list",
            Arc::new(ListArray::from_iter_primitive::<Int32Type, _, _>(vec![
                Some(vec![Some(1)]),
                Some(vec![Some(2)]),
                Some(vec![Some(3)]),
            ])),
        ),
        (
            "large_list",
            Arc::new(LargeListArray::from_iter_primitive::<Int32Type, _, _>(
                vec![
                    Some(vec![Some(1)]),
                    Some(vec![Some(2)]),
                    Some(vec![Some(3)]),
                ],
            )),
        ),
        (
            "fixed_list",
            Arc::new(FixedSizeListArray::from_iter_primitive::<Int32Type, _, _>(
                vec![
                    Some(vec![Some(1)]),
                    Some(vec![Some(2)]),
                    Some(vec![Some(3)]),
                ],
                1,
            )),
        ),
        (
            "struct",
            Arc::new(StructArray::from(vec![(
                Arc::new(Field::new("x", DataType::Int32, true)),
                Arc::new(Int32Array::from(vec![1, 2, 3])) as ArrayRef,
            )])),
        ),
        ("map", {
            let mut builder = MapBuilder::new(None, StringBuilder::new(), Int32Builder::new());
            for (key, value) in [("a", 1), ("b", 2), ("c", 3)] {
                builder.keys().append_value(key);
                builder.values().append_value(value);
                builder.append(true).unwrap();
            }
            Arc::new(builder.finish())
        }),
    ];
    for (name, column) in columns {
        let schema = Arc::new(Schema::new(vec![Field::new(
            name,
            column.data_type().clone(),
            true,
        )]));
        let digest = |order: &[u32]| {
            let taken = arrow::compute::take(
                &column,
                &arrow::array::UInt32Array::from(order.to_vec()),
                None,
            )
            .unwrap();
            let mut digest = super::ValueDigest::new(&schema, Path::new("o")).unwrap();
            digest.push(&RecordBatch::try_new(schema.clone(), vec![taken]).unwrap());
            digest.finish();
            digest
        };
        let original = digest(&[0, 1, 2]);
        assert_eq!(
            super::first_difference(&original, &digest(&[0, 1, 2])),
            None,
            "{name}"
        );
        let swapped = super::first_difference(&original, &digest(&[1, 0, 2]));
        assert!(
            swapped.as_ref().is_some_and(|m| m.contains("row 1")),
            "{name}: {swapped:?}"
        );
        let tail = super::first_difference(&original, &digest(&[0, 1, 1]));
        assert!(tail.is_some_and(|m| m.contains("row 3")), "{name}");
    }
}

#[test]
fn unsupported_types_nested_in_other_types_are_refused() {
    let dictionary = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let item = Arc::new(Field::new("item", dictionary.clone(), true));
    for nested in [
        DataType::List(item.clone()),
        DataType::LargeList(item.clone()),
        DataType::FixedSizeList(item.clone(), 1),
        DataType::Map(
            Arc::new(Field::new(
                "entries",
                DataType::Struct(
                    vec![
                        Field::new("key", DataType::Utf8, false),
                        Field::new("value", dictionary.clone(), true),
                    ]
                    .into(),
                ),
                false,
            )),
            false,
        ),
        DataType::Struct(vec![Field::new("inner", dictionary.clone(), true)].into()),
    ] {
        let schema = Arc::new(Schema::new(vec![Field::new("n", nested.clone(), true)]));
        let error = super::ValueDigest::new(&schema, Path::new("o")).err();
        assert!(error.is_some(), "{nested}");
    }
}

#[test]
fn encodings_without_a_canonical_form_are_refused() {
    use arrow::datatypes::{UnionFields, UnionMode};
    let item = Arc::new(Field::new("item", DataType::Int32, true));
    for unsupported in [
        DataType::Union(
            [(0i8, Arc::new(Field::new("a", DataType::Int32, true)))]
                .into_iter()
                .collect::<UnionFields>(),
            UnionMode::Dense,
        ),
        DataType::RunEndEncoded(
            Arc::new(Field::new("run_ends", DataType::Int32, false)),
            item.clone(),
        ),
        DataType::ListView(item.clone()),
        DataType::LargeListView(item),
    ] {
        let schema = Arc::new(Schema::new(vec![Field::new(
            "u",
            unsupported.clone(),
            true,
        )]));
        assert!(
            super::ValueDigest::new(&schema, Path::new("o")).is_err(),
            "{unsupported}"
        );
    }
}
