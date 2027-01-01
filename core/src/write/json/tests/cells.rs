use super::*;

fn compared(array: ArrayRef) -> String {
    let whole = batch(vec![("a", array.clone()), ("b", array.clone())]);
    assert_same(std::slice::from_ref(&whole));
    if array.len() > 1 {
        assert_same(&[whole.slice(1, array.len() - 1)]);
    }
    String::from_utf8(written(&[batch(vec![("a", array)])], &LINES, 0).0).unwrap()
}

#[test]
fn numbers_match_the_map_encoding() {
    compared(Arc::new(BooleanArray::from(vec![
        Some(true),
        None,
        Some(false),
    ])));
    compared(Arc::new(Int8Array::from(vec![
        Some(i8::MIN),
        None,
        Some(i8::MAX),
    ])));
    compared(Arc::new(Int16Array::from(vec![
        Some(i16::MIN),
        None,
        Some(i16::MAX),
    ])));
    compared(Arc::new(Int32Array::from(vec![
        Some(i32::MIN),
        None,
        Some(0),
    ])));
    compared(Arc::new(Int64Array::from(vec![
        Some(i64::MIN),
        None,
        Some(i64::MAX),
    ])));
    compared(Arc::new(UInt8Array::from(vec![
        Some(u8::MAX),
        None,
        Some(0),
    ])));
    compared(Arc::new(UInt16Array::from(vec![
        Some(u16::MAX),
        None,
        Some(0),
    ])));
    compared(Arc::new(UInt32Array::from(vec![
        Some(u32::MAX),
        None,
        Some(0),
    ])));
    compared(Arc::new(UInt64Array::from(vec![
        Some(u64::MAX),
        None,
        Some(0),
    ])));
}

#[test]
fn floats_match_and_non_finite_values_are_text() {
    let values = [0.0, -0.0, 1.0, 0.1, 1e16, 1e300, 5e-324, f64::MAX, f64::MIN];
    compared(Arc::new(Float64Array::from(values.to_vec())));
    compared(Arc::new(Float32Array::from(vec![
        0.1,
        f32::MAX,
        f32::MIN_POSITIVE,
        f32::NAN,
    ])));
    compared(Arc::new(Float16Array::from(vec![
        half(0.5),
        half(f32::INFINITY),
        half(f32::NAN),
    ])));
    let text = compared(Arc::new(Float64Array::from(vec![
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ])));
    assert_eq!(text, "{\"a\":\"NaN\"}\n{\"a\":\"inf\"}\n{\"a\":\"-inf\"}\n");
}

fn half(value: f32) -> <arrow::datatypes::Float16Type as ArrowPrimitiveType>::Native {
    let single = Float32Array::from(vec![value]);
    let cast = arrow::compute::cast(&single, &DataType::Float16).unwrap();
    cast.as_primitive::<arrow::datatypes::Float16Type>()
        .value(0)
}

#[test]
fn every_character_that_needs_an_escape_is_escaped_at_every_position() {
    let mut cells = Vec::new();
    for code in (0..=0x80u32).chain([0xe9, 0x2028, 0x1f600]) {
        let character = char::from_u32(code).unwrap();
        for before in [0, 1, 63, 64, 65, 130] {
            cells.push(Some(format!("{}{character}é", "x".repeat(before))));
        }
    }
    cells.extend([None, Some(String::new())]);
    compared(Arc::new(StringArray::from(cells.clone())));
    compared(Arc::new(LargeStringArray::from(cells.clone())));
    compared(Arc::new(StringViewArray::from(cells)));
}

#[test]
fn binary_values_match_the_map_encoding() {
    let values: Vec<Option<&[u8]>> = vec![Some(b"\x00\xffabc"), None, Some(b"")];
    compared(Arc::new(BinaryArray::from(values.clone())));
    compared(Arc::new(LargeBinaryArray::from(values.clone())));
    compared(Arc::new(BinaryViewArray::from(values)));
    compared(Arc::new(
        FixedSizeBinaryArray::try_from_iter([[1u8, 2], [255, 0]].iter()).unwrap(),
    ));
}

#[test]
fn dates_and_timestamps_match_from_year_1_to_9999() {
    compared(Arc::new(Date32Array::from(vec![
        Some(-719_162),
        Some(2_932_896),
        None,
        Some(-1),
        Some(19_782),
    ])));
    let day = 86_400_000_000i64;
    compared(Arc::new(TimestampMicrosecondArray::from(vec![
        Some(-719_162 * day),
        Some(2_932_897 * day - 1),
        None,
        Some(0),
        Some(1),
        Some(1_000),
        Some(120_000),
        Some(-1),
        Some(1_700_000_000_123_450),
    ])));
}

#[test]
fn a_date_out_of_range_is_refused_after_the_rows_before_it() {
    for column in [
        Arc::new(Date32Array::from(vec![0, 1, -719_163, 3])) as ArrayRef,
        Arc::new(Date32Array::from(vec![0, i32::MAX])),
        Arc::new(TimestampMicrosecondArray::from(vec![0, i64::MIN])),
    ] {
        let item = Arc::new(Field::new("day", column.data_type().clone(), true));
        let inside = StructArray::new(vec![item].into(), vec![column.clone()], None);
        for batch in [
            batch(vec![("when", column.clone())]),
            batch(vec![("outer", Arc::new(inside))]),
        ] {
            let (_, refusal) = through_a_map(std::slice::from_ref(&batch));
            assert_eq!(refusal.unwrap().kind(), "temporal-out-of-range");
            assert_same(&[batch]);
        }
    }
}

#[test]
fn types_without_a_json_value_stay_null() {
    let text = compared(Arc::new(Decimal128Array::from(vec![1, 2])));
    assert_eq!(text, "{\"a\":null}\n{\"a\":null}\n");
    compared(Arc::new(Time64MicrosecondArray::from(vec![1, 2])));
    compared(Arc::new(NullArray::new(2)));
}

pub(super) fn pair(left: &str, right: &str) -> StructArray {
    StructArray::new(
        Fields::from(vec![
            Field::new(left, DataType::Int32, true),
            Field::new(right, DataType::Utf8, true),
        ]),
        vec![
            Arc::new(Int32Array::from(vec![Some(1), None, Some(3)])),
            Arc::new(StringArray::from(vec![Some("a\"b"), Some("c"), None])),
        ],
        Some(NullBuffer::from(vec![true, false, true])),
    )
}

#[test]
fn nested_values_match_the_map_encoding() {
    compared(Arc::new(pair("x", "quoted \"name\"")));
    compared(Arc::new(StructArray::new_empty_fields(2, None)));
    let numbers = || {
        vec![
            Some(vec![Some(1), None]),
            None,
            Some(vec![]),
            Some(vec![Some(4)]),
        ]
    };
    compared(Arc::new(ListArray::from_iter_primitive::<Int32Type, _, _>(
        numbers(),
    )));
    compared(Arc::new(LargeListArray::from_iter_primitive::<
        Int32Type,
        _,
        _,
    >(numbers())));
    compared(Arc::new(FixedSizeListArray::from_iter_primitive::<
        Int32Type,
        _,
        _,
    >(
        [
            Some(vec![Some(1), Some(2)]),
            None,
            Some(vec![None, Some(4)]),
        ],
        2,
    )));
    let item = Arc::new(Field::new("item", pair("x", "y").data_type().clone(), true));
    let offsets = OffsetBuffer::new(vec![0, 2, 2, 3].into());
    compared(Arc::new(ListArray::new(
        item,
        offsets,
        Arc::new(pair("x", "y")),
        None,
    )));
}

#[test]
fn lists_deeper_than_the_depth_limit_become_null() {
    let mut array: ArrayRef = Arc::new(Int32Array::from(vec![7]));
    for _ in 0..35 {
        let item = Arc::new(Field::new("item", array.data_type().clone(), true));
        let offsets = OffsetBuffer::new(vec![0, 1].into());
        array = Arc::new(ListArray::new(item, offsets, array, None));
    }
    assert!(compared(array).contains("[null]"));
}

#[test]
fn a_repeated_name_keeps_the_first_place_and_the_last_value() {
    let numbers = |first| Arc::new(Int32Array::from(vec![first, first + 1])) as ArrayRef;
    let repeated = batch(vec![
        ("a", numbers(1)),
        ("b", numbers(3)),
        ("a", numbers(5)),
    ]);
    assert_same(std::slice::from_ref(&repeated));
    let text = written(&[repeated], &LINES, 0).0;
    assert_eq!(text, b"{\"a\":5,\"b\":3}\n{\"a\":6,\"b\":4}\n");
    assert_eq!(
        compared(Arc::new(pair("x", "x"))).lines().next(),
        Some(r#"{"a":{"x":"a\"b"}}"#)
    );
}

pub(super) fn map(keys: ArrayRef, offsets: Vec<i32>) -> MapArray {
    let values = Int32Array::from_iter_values(0..keys.len() as i32);
    let entries = StructArray::new(
        Fields::from(vec![
            Field::new("key", keys.data_type().clone(), false),
            Field::new("value", DataType::Int32, true),
        ]),
        vec![keys, Arc::new(values)],
        None,
    );
    let field = Arc::new(Field::new("entries", entries.data_type().clone(), false));
    MapArray::new(
        field,
        OffsetBuffer::new(offsets.into()),
        entries,
        None,
        false,
    )
}

#[test]
fn maps_match_and_a_repeated_key_is_refused() {
    let texts = |keys: Vec<&str>| Arc::new(StringArray::from(keys)) as ArrayRef;
    compared(Arc::new(map(
        texts(vec!["a", "b\n", "a"]),
        vec![0, 2, 2, 3],
    )));
    compared(Arc::new(map(
        Arc::new(Int32Array::from(vec![1, 2, 1])),
        vec![0, 2, 3],
    )));
    let repeated = batch(vec![(
        "m",
        Arc::new(map(texts(vec!["x", "a", "a"]), vec![0, 1, 3])),
    )]);
    let (before, refusal) = through_a_map(std::slice::from_ref(&repeated));
    assert_eq!(before, b"{\"m\":{\"x\":0}}\n");
    assert_eq!(refusal.unwrap().kind(), "map-key-collision");
    assert_same(&[repeated]);
}
