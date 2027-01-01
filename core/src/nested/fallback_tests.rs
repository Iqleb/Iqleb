use super::tests::{fallback_cell, field, one_member};
use super::*;
use arrow::array::{Array, ArrayRef, AsArray};
use arrow::array::{
    Date32Array, ListArray, MapBuilder, StringArray, StringBuilder, StructArray,
    TimestampMicrosecondArray,
};
use arrow::datatypes::{DataType, Field};
use std::path::Path;
use std::sync::Arc;

#[test]
fn leaves_only_the_fallback_sees_render_as_arrow_displays_them() {
    use arrow::array::{
        Date64Array, Decimal128Array, Decimal256Array, Decimal32Array, Decimal64Array,
        DictionaryArray, DurationMicrosecondArray, DurationMillisecondArray,
        DurationNanosecondArray, DurationSecondArray, Int32Array, Int8Array, IntervalDayTimeArray,
        IntervalMonthDayNanoArray, IntervalYearMonthArray, LargeListViewArray, ListViewArray,
        RunArray, Time32MillisecondArray, Time32SecondArray, Time64MicrosecondArray,
        Time64NanosecondArray, TimestampMillisecondArray, TimestampNanosecondArray,
        TimestampSecondArray,
    };
    use arrow::buffer::ScalarBuffer;
    use arrow::datatypes::{i256, Int32Type, Int8Type, IntervalDayTime, IntervalMonthDayNano};

    let cases: Vec<(ArrayRef, &str)> = vec![
        (
            Arc::new(Date64Array::from(vec![1_700_000_000_123])),
            r#""2023-11-14""#,
        ),
        (
            Arc::new(Time32SecondArray::from(vec![3_661])),
            r#""01:01:01""#,
        ),
        (
            Arc::new(Time32MillisecondArray::from(vec![3_661_005])),
            r#""01:01:01.005""#,
        ),
        (
            Arc::new(Time64MicrosecondArray::from(vec![3_661_000_005])),
            r#""01:01:01.000005""#,
        ),
        (
            Arc::new(Time64NanosecondArray::from(vec![3_661_000_000_005])),
            r#""01:01:01.000000005""#,
        ),
        (
            Arc::new(TimestampSecondArray::from(vec![1_700_000_000])),
            r#""2023-11-14T22:13:20""#,
        ),
        (
            Arc::new(TimestampNanosecondArray::from(vec![-1])),
            r#""1969-12-31T23:59:59.999999999""#,
        ),
        (
            Arc::new(TimestampMillisecondArray::from(vec![1_700_000_000_123]).with_timezone("UTC")),
            r#""2023-11-14T22:13:20.123Z""#,
        ),
        (
            Arc::new(
                TimestampMicrosecondArray::from(vec![1_700_000_000_000_000])
                    .with_timezone("+05:30"),
            ),
            r#""2023-11-15T03:43:20+05:30""#,
        ),
        (
            Arc::new(TimestampNanosecondArray::from(vec![0]).with_timezone("America/New_York")),
            r#""1969-12-31T19:00:00-05:00""#,
        ),
        (
            Arc::new(DurationSecondArray::from(vec![129_600])),
            r#""PT129600S""#,
        ),
        (
            Arc::new(DurationMillisecondArray::from(vec![-1_500])),
            r#""-PT1.5S""#,
        ),
        (
            Arc::new(DurationMicrosecondArray::from(vec![1])),
            r#""PT0.000001S""#,
        ),
        (
            Arc::new(DurationNanosecondArray::from(vec![86_400_000_000_001])),
            r#""PT86400.000000001S""#,
        ),
        (
            Arc::new(IntervalYearMonthArray::from(vec![14])),
            r#""1 years 2 mons""#,
        ),
        (
            Arc::new(IntervalDayTimeArray::from(vec![IntervalDayTime::new(
                2, 3_000,
            )])),
            r#""2 days 3.000 secs""#,
        ),
        (
            Arc::new(IntervalMonthDayNanoArray::from(vec![
                IntervalMonthDayNano::new(1, 2, 3_000_000_000),
            ])),
            r#""1 mons 2 days 3.000000000 secs""#,
        ),
        (
            Arc::new(
                Decimal32Array::from(vec![-150])
                    .with_precision_and_scale(5, 2)
                    .unwrap(),
            ),
            "-1.50",
        ),
        (
            Arc::new(
                Decimal64Array::from(vec![12_345_678])
                    .with_precision_and_scale(12, 3)
                    .unwrap(),
            ),
            "12345.678",
        ),
        (
            Arc::new(
                Decimal128Array::from(vec![123])
                    .with_precision_and_scale(5, -2)
                    .unwrap(),
            ),
            "12300",
        ),
        (
            Arc::new(
                Decimal256Array::from(vec![i256::from_i128(
                    -123_456_789_012_345_678_901_234_567_890,
                )])
                .with_precision_and_scale(40, 5)
                .unwrap(),
            ),
            "-1234567890123456789012345.67890",
        ),
        (
            Arc::new(DictionaryArray::<Int32Type>::from_iter([Some("red")])),
            r#""red""#,
        ),
        (
            Arc::new(
                DictionaryArray::<Int8Type>::try_new(
                    Int8Array::from(vec![1]),
                    Arc::new(
                        Decimal128Array::from(vec![5, 12_345])
                            .with_precision_and_scale(10, 2)
                            .unwrap(),
                    ),
                )
                .unwrap(),
            ),
            "123.45",
        ),
        (
            Arc::new(ListViewArray::new(
                Arc::new(Field::new("item", DataType::Int32, true)),
                ScalarBuffer::from(vec![0]),
                ScalarBuffer::from(vec![2]),
                Arc::new(Int32Array::from(vec![Some(1), None])),
                None,
            )),
            "[1,null]",
        ),
        (
            Arc::new(LargeListViewArray::new(
                Arc::new(Field::new("item", DataType::Utf8, true)),
                ScalarBuffer::from(vec![0]),
                ScalarBuffer::from(vec![1]),
                Arc::new(StringArray::from(vec!["z"])),
                None,
            )),
            r#"["z"]"#,
        ),
        (
            Arc::new(
                RunArray::<Int32Type>::try_new(
                    &Int32Array::from(vec![1]),
                    &StringArray::from(vec!["run"]),
                )
                .unwrap(),
            ),
            r#""run""#,
        ),
    ];
    for (array, expected) in cases {
        let datatype = array.data_type().clone();
        assert_eq!(
            fallback_cell(one_member(array)),
            format!(r#"{{"v":{expected}}}"#),
            "{datatype}"
        );
    }
}

#[test]
fn map_keys_of_every_leaf_type_render_as_their_text() {
    use arrow::array::{
        Decimal128Builder, Int32Builder, StringDictionaryBuilder, TimestampMillisecondBuilder,
    };
    use arrow::datatypes::Int32Type;

    let mut by_year = MapBuilder::new(None, Int32Builder::new(), StringBuilder::new());
    by_year.keys().append_value(2024);
    by_year.values().append_value("leap");
    by_year.append(true).unwrap();
    let mut by_instant = MapBuilder::new(
        None,
        TimestampMillisecondBuilder::new(),
        StringBuilder::new(),
    );
    by_instant.keys().append_value(1_700_000_000_123);
    by_instant.values().append_null();
    by_instant.append(true).unwrap();
    let mut by_price = MapBuilder::new(
        None,
        Decimal128Builder::new()
            .with_precision_and_scale(10, 2)
            .unwrap(),
        StringBuilder::new(),
    );
    by_price.keys().append_value(150);
    by_price.values().append_value("cheap");
    by_price.append(true).unwrap();

    assert_eq!(
        fallback_cell(Arc::new(by_year.finish())),
        r#"{"2024":"leap"}"#
    );
    assert_eq!(
        fallback_cell(Arc::new(by_instant.finish())),
        r#"{"2023-11-14T22:13:20.123":null}"#
    );
    assert_eq!(
        fallback_cell(Arc::new(by_price.finish())),
        r#"{"1.50":"cheap"}"#
    );

    let mut by_code = MapBuilder::new(
        None,
        StringDictionaryBuilder::<Int32Type>::new(),
        Decimal128Builder::new()
            .with_precision_and_scale(38, 4)
            .unwrap(),
    );
    by_code.keys().append_value("red");
    by_code.values().append_value(90_071_992_547_409_930_001);
    by_code.append(true).unwrap();
    let by_code: ArrayRef = Arc::new(by_code.finish());
    assert_eq!(fallback_cell(by_code), r#"{"red":9007199254740993.0001}"#);

    let mut by_amount = MapBuilder::new(
        None,
        Decimal128Builder::new()
            .with_precision_and_scale(38, 4)
            .unwrap(),
        StringBuilder::new(),
    );
    by_amount.keys().append_value(90_071_992_547_409_930_001);
    by_amount.values().append_value("big");
    by_amount.keys().append_value(90_071_992_547_409_930_002);
    by_amount.values().append_value("bigger");
    by_amount.append(true).unwrap();
    by_amount.keys().append_value(150);
    by_amount.values().append_value("first");
    by_amount.keys().append_value(150);
    by_amount.values().append_value("second");
    by_amount.append(true).unwrap();
    let by_amount: ArrayRef = Arc::new(by_amount.finish());
    assert_eq!(
        fallback_cell(by_amount.slice(0, 1)),
        r#"{"9007199254740993.0001":"big","9007199254740993.0002":"bigger"}"#
    );
    let err = nested_to_json_string(&by_amount, Path::new("input.arrow"), "payload").unwrap_err();
    assert_eq!(err.kind(), "map-key-collision", "{err}");
    assert_eq!(
        array_value_to_json(by_amount.as_ref(), 0, Path::new("input.arrow"), "payload").unwrap(),
        serde_json::json!({"9007199254740993.0001": "big", "9007199254740993.0002": "bigger"})
    );
}

#[test]
fn encoded_leaves_render_the_values_they_stand_for() {
    use arrow::array::{DictionaryArray, Int32Array, Int8Array, NullArray, RunArray};
    use arrow::buffer::OffsetBuffer;
    use arrow::datatypes::{Int32Type, Int8Type};

    let labels: ArrayRef = Arc::new(
        DictionaryArray::<Int8Type>::try_new(
            Int8Array::from(vec![0, 1]),
            Arc::new(StringArray::from(vec![None, Some("x")])),
        )
        .unwrap(),
    );
    let cells =
        nested_to_json_string(&one_member(labels), Path::new("input.arrow"), "payload").unwrap();
    let cells = cells.as_string::<i32>();
    assert_eq!(cells.value(0), r#"{"v":null}"#);
    assert_eq!(cells.value(1), r#"{"v":"x"}"#);

    let runs = RunArray::<Int32Type>::try_new(
        &Int32Array::from(vec![2, 4]),
        &StringArray::from(vec!["a", "b"]),
    )
    .unwrap();
    let lists: ArrayRef = Arc::new(ListArray::new(
        Arc::new(Field::new("item", runs.data_type().clone(), true)),
        OffsetBuffer::new(vec![0, 1, 3, 4].into()),
        Arc::new(runs),
        None,
    ));
    let cells = nested_to_json_string(&lists, Path::new("input.arrow"), "payload").unwrap();
    let cells: Vec<_> = cells.as_string::<i32>().iter().flatten().collect();
    assert_eq!(cells, [r#"["a"]"#, r#"["a","b"]"#, r#"["b"]"#]);

    assert_eq!(
        fallback_cell(one_member(Arc::new(NullArray::new(1)))),
        r#"{"v":null}"#
    );
}

#[test]
fn a_leaf_the_renderer_cannot_write_is_refused_with_its_column() {
    use arrow::array::{Int32Array, Time32SecondArray, TimestampSecondArray, UnionArray};
    use arrow::buffer::ScalarBuffer;
    use arrow::datatypes::UnionFields;

    let union = UnionArray::try_new(
        UnionFields::try_new(vec![0_i8], vec![Field::new("i", DataType::Int32, true)]).unwrap(),
        ScalarBuffer::from(vec![0_i8]),
        None,
        vec![Arc::new(Int32Array::from(vec![7])) as ArrayRef],
    )
    .unwrap();
    for (leaf, kind, column) in [
        (
            Arc::new(Time32SecondArray::from(vec![90_000])) as ArrayRef,
            "temporal-out-of-range",
            "payload.v",
        ),
        (
            Arc::new(TimestampSecondArray::from(vec![0]).with_timezone("Not/AZone")),
            "value-out-of-range",
            "payload.v",
        ),
        (Arc::new(union), "unsupported-arrow-column", "'payload'"),
    ] {
        let datatype = leaf.data_type().clone();
        let err = nested_to_json_string(&one_member(leaf), Path::new("input.arrow"), "payload")
            .unwrap_err();
        assert_eq!(err.kind(), kind, "{datatype}: {err}");
        assert!(err.to_string().contains(column), "{datatype}: {err}");
    }
}

#[test]
fn an_out_of_range_date_in_a_json_text_column_does_not_advise_a_conversion_that_fails_alike() {
    let when: ArrayRef = Arc::new(Date32Array::from(vec![i32::MAX]));
    let array: ArrayRef = Arc::new(StructArray::from(vec![field("ends_on", when)]));
    let err = nested_to_json_string(&array, Path::new("far_date.parquet"), "span").unwrap_err();
    assert_eq!(err.kind(), "temporal-out-of-range");
    assert_eq!(
        err.to_string(),
        "Non-null Date32 value 2147483647 in column 'span.ends_on' of 'far_date.parquet' is outside Iqleb's supported calendar range and cannot be represented without changing it to null or blank."
    );
}
