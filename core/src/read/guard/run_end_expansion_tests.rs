use super::{run_end_bytes, run_end_excess, run_end_row_bytes};
use arrow::array::{
    Array, ArrayRef, BinaryArray, BinaryViewArray, BooleanArray, Date32Array, Date64Array,
    Decimal128Array, Decimal256Array, DurationMicrosecondArray, FixedSizeBinaryArray,
    FixedSizeListArray, Float16Array, Float32Array, Float64Array, GenericListArray,
    GenericListViewArray, Int16Array, Int32Array, Int64Array, Int8Array, IntervalMonthDayNanoArray,
    LargeBinaryArray, LargeStringArray, MapArray, NullArray, OffsetSizeTrait, PrimitiveArray,
    RunArray, StringArray, StringViewArray, StructArray, Time32SecondArray, Time64MicrosecondArray,
    TimestampMicrosecondArray, UInt16Array, UInt32Array, UInt64Array, UInt8Array,
};
use arrow::buffer::{NullBuffer, OffsetBuffer, ScalarBuffer};
use arrow::datatypes::{
    i256, ArrowPrimitiveType, DataType, Field, Float16Type, Int16Type, Int32Type, Int64Type,
    IntervalMonthDayNanoType, RunEndIndexType, TimeUnit,
};
use std::num::Saturating;
use std::sync::Arc;

fn runs<K: RunEndIndexType>(ends: Vec<K::Native>, values: ArrayRef) -> ArrayRef {
    Arc::new(
        RunArray::<K>::try_new(
            &PrimitiveArray::<K>::new(ScalarBuffer::from(ends), None),
            values.as_ref(),
        )
        .unwrap(),
    )
}

fn single(rows: i32, values: ArrayRef) -> ArrayRef {
    runs::<Int32Type>(vec![rows], values)
}

fn total(array: &ArrayRef) -> u128 {
    run_end_bytes(array, Saturating(1)).0
}

fn refused_at(array: &ArrayRef, limit: usize) -> bool {
    run_end_excess(&[("c", array)], limit).is_some()
}

fn assert_charged(array: &ArrayRef, expected: u128) {
    assert_eq!(total(array), expected);
    assert!(!refused_at(array, expected as usize));
    assert_eq!(
        run_end_excess(&[("c", array)], expected as usize - 1),
        Some(("c", expected))
    );
}

fn item(values: &ArrayRef) -> Arc<Field> {
    Arc::new(Field::new("item", values.data_type().clone(), true))
}

fn list<O: OffsetSizeTrait>(offsets: Vec<O>, values: ArrayRef) -> ArrayRef {
    let offsets = OffsetBuffer::new(ScalarBuffer::from(offsets));
    Arc::new(GenericListArray::<O>::new(
        item(&values),
        offsets,
        values,
        None,
    ))
}

fn fixed_list(size: i32, values: ArrayRef) -> ArrayRef {
    Arc::new(FixedSizeListArray::new(item(&values), size, values, None))
}

fn list_view<O: OffsetSizeTrait>(
    offsets: Vec<O>,
    sizes: Vec<O>,
    values: ArrayRef,
    nulls: Option<NullBuffer>,
) -> ArrayRef {
    let (offsets, sizes) = (ScalarBuffer::from(offsets), ScalarBuffer::from(sizes));
    Arc::new(GenericListViewArray::<O>::new(
        item(&values),
        offsets,
        sizes,
        values,
        nulls,
    ))
}

fn map(keys: Vec<&str>, values: ArrayRef) -> ArrayRef {
    let entries = StructArray::from(vec![
        (
            Arc::new(Field::new("key", DataType::Utf8, false)),
            Arc::new(StringArray::from(keys)) as ArrayRef,
        ),
        (
            Arc::new(Field::new("value", values.data_type().clone(), true)),
            values,
        ),
    ]);
    let offsets = OffsetBuffer::from_lengths([entries.len()]);
    let field = Field::new("entries", entries.data_type().clone(), false);
    Arc::new(MapArray::new(
        Arc::new(field),
        offsets,
        entries,
        None,
        false,
    ))
}

fn thousand_bytes() -> ArrayRef {
    single(1000, Arc::new(Int8Array::from(vec![7])))
}

#[test]
fn a_plain_column_is_never_charged() {
    let plain: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3]));
    assert_eq!(total(&plain), 0);
    assert_eq!(run_end_excess(&[("c", &plain)], 0), None);
}

#[test]
fn an_int8_row_costs_its_index_its_width_and_the_widened_copy() {
    let array = single(1000, Arc::new(Int8Array::from(vec![7])));
    assert_charged(&array, 17_000);
}

#[test]
fn every_numeric_width_is_charged_by_its_normalized_width() {
    let cases: Vec<(ArrayRef, u128)> = vec![
        (Arc::new(BooleanArray::from(vec![true])), 10),
        (Arc::new(Int16Array::from(vec![1])), 18),
        (Arc::new(UInt8Array::from(vec![1])), 17),
        (Arc::new(UInt16Array::from(vec![1])), 18),
        (Arc::new(UInt32Array::from(vec![1])), 20),
        (Arc::new(UInt64Array::from(vec![1])), 24),
        (
            Arc::new(Float16Array::from(vec![Float16Type::default_value()])),
            18,
        ),
        (Arc::new(Float32Array::from(vec![1.0])), 20),
        (Arc::new(Date64Array::from(vec![1])), 28),
        (Arc::new(NullArray::new(1)), 12),
        (Arc::new(LargeBinaryArray::from(vec![&b""[..]])), 20),
        (Arc::new(BinaryViewArray::from(vec![&b""[..]])), 28),
        (
            Arc::new(IntervalMonthDayNanoArray::from(vec![
                IntervalMonthDayNanoType::make_value(1, 1, 1),
            ])),
            68,
        ),
        (Arc::new(Int32Array::from(vec![1])), 20),
        (Arc::new(Int64Array::from(vec![1])), 24),
        (Arc::new(Float64Array::from(vec![1.0])), 24),
        (Arc::new(Date32Array::from(vec![1])), 16),
        (Arc::new(TimestampMicrosecondArray::from(vec![1])), 24),
    ];
    for (values, per_row) in cases {
        let data_type = values.data_type().clone();
        let array = single(100, values);
        assert_eq!(total(&array), 100 * per_row, "{data_type}");
    }
}

#[test]
fn text_types_are_charged_by_the_run_weighted_length_of_their_values() {
    let values: ArrayRef = Arc::new(StringArray::from(vec!["ab", "cdef"]));
    let array = runs::<Int32Type>(vec![3, 8], values);
    assert_charged(&array, 8 * 12 + 3 * 2 + 5 * 4);
}

#[test]
fn a_long_value_in_a_long_run_is_charged_in_full() {
    let value = "x".repeat(1000);
    let array = single(100, Arc::new(StringArray::from(vec![value.as_str()])));
    assert_eq!(total(&array), 100 * 12 + 100 * 1000);
}

#[test]
fn a_short_run_of_a_long_value_next_to_a_long_run_of_a_short_one_is_not_averaged() {
    let long = "y".repeat(1000);
    let values: ArrayRef = Arc::new(StringArray::from(vec![long.as_str(), "z"]));
    let array = runs::<Int32Type>(vec![1, 1001], values);
    assert_eq!(total(&array), 1001 * 12 + 1000 + 1000);
}

#[test]
fn binary_and_wide_text_are_charged_for_the_copy_the_cast_makes() {
    let binary = single(10, Arc::new(BinaryArray::from(vec![&b"abc"[..]])));
    assert_eq!(total(&binary), 10 * 12 + 30);
    let large = single(10, Arc::new(LargeStringArray::from(vec!["abc"])));
    assert_eq!(total(&large), 10 * 20 + 60);
    let view = single(10, Arc::new(StringViewArray::from(vec!["abc"])));
    assert_eq!(total(&view), 10 * 28 + 60);
    let large_binary = single(10, Arc::new(LargeBinaryArray::from(vec![&b"abc"[..]])));
    assert_eq!(total(&large_binary), 10 * 20 + 60);
    let binary_view = single(10, Arc::new(BinaryViewArray::from(vec![&b"abc"[..]])));
    assert_eq!(total(&binary_view), 10 * 28 + 60);
}

#[test]
fn values_written_as_text_are_charged_the_text_the_writer_produces() {
    let decimal: ArrayRef = Arc::new(
        Decimal128Array::from(vec![15_i128])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    );
    assert_eq!(total(&single(10, decimal)), 10 * (8 + 16 + 44));
    let wide: ArrayRef = Arc::new(
        Decimal256Array::from(vec![i256::from_i128(15)])
            .with_precision_and_scale(40, 2)
            .unwrap(),
    );
    assert_eq!(total(&single(10, wide)), 10 * (8 + 32 + 44));
    let time: ArrayRef = Arc::new(Time32SecondArray::from(vec![1]));
    assert_eq!(total(&single(10, time)), 10 * (8 + 4 + 44));
    let duration: ArrayRef = Arc::new(DurationMicrosecondArray::from(vec![1]));
    assert_eq!(total(&single(10, duration)), 10 * (8 + 8 + 44));
    let fixed: ArrayRef =
        Arc::new(FixedSizeBinaryArray::try_from_iter(vec![vec![1_u8, 2, 3]].into_iter()).unwrap());
    assert_eq!(total(&single(10, fixed)), 10 * (8 + 6 + 4));
}

#[test]
fn the_run_end_width_does_not_change_the_charge() {
    let values: ArrayRef = Arc::new(Int64Array::from(vec![1, 2]));
    let narrow = runs::<Int16Type>(vec![10, 20], values.clone());
    let wide = runs::<Int64Type>(vec![10, 20], values.clone());
    let medium = runs::<Int32Type>(vec![10, 20], values);
    assert_eq!(total(&narrow), 20 * 24);
    assert_eq!(total(&wide), 20 * 24);
    assert_eq!(total(&medium), 20 * 24);
}

#[test]
fn a_sliced_column_is_charged_for_its_own_rows_and_runs() {
    let values: ArrayRef = Arc::new(StringArray::from(vec!["a", "bcd", "ef"]));
    let array = runs::<Int32Type>(vec![4, 10, 12], values);
    let sliced = array.slice(2, 6);
    assert_eq!(total(&sliced), 6 * 12 + 2 + 4 * 3);
    let tail = array.slice(10, 2);
    assert_eq!(total(&tail), 2 * 12 + 2 * 2);
    let empty = array.slice(3, 0);
    assert_eq!(total(&empty), 0);
}

#[test]
fn a_struct_value_is_charged_for_every_child() {
    let fields: Vec<Field> = vec![
        Field::new("a", DataType::Int8, true),
        Field::new("b", DataType::Utf8, true),
    ];
    let values: ArrayRef = Arc::new(StructArray::new(
        fields.into(),
        vec![
            Arc::new(Int8Array::from(vec![1, 2])) as ArrayRef,
            Arc::new(StringArray::from(vec!["pq", "rstu"])) as ArrayRef,
        ],
        None,
    ));
    let array = runs::<Int32Type>(vec![2, 5], values);
    assert_eq!(total(&array), 5 * (8 + 9 + 4) + 2 * 2 + 3 * 4);
}

#[test]
fn a_run_end_column_inside_another_column_is_charged_for_the_whole_child() {
    let inner = thousand_bytes();
    let field = Field::new("r", inner.data_type().clone(), true);
    let cases: [ArrayRef; 4] = [
        Arc::new(StructArray::new(
            vec![field].into(),
            vec![inner.clone()],
            None,
        )),
        list(vec![0_i32, 1000], inner.clone()),
        list(vec![0_i64, 1000], inner.clone()),
        fixed_list(500, inner),
    ];
    for wrapped in cases {
        assert_eq!(total(&wrapped), 17_000, "{}", wrapped.data_type());
    }
}

#[test]
fn a_list_value_is_charged_for_each_element_of_each_repeat() {
    let child: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3, 4]));
    let array = runs::<Int32Type>(vec![2, 7], list(vec![0_i32, 3, 4], child.clone()));
    assert_eq!(total(&array), 7 * 12 + (2 * 3 + 5) * 16);
    let array = runs::<Int32Type>(vec![2, 7], list(vec![0_i64, 3, 4], child));
    assert_eq!(total(&array), 7 * 20 + (2 * 3 + 5) * 16);
}

#[test]
fn a_run_end_column_inside_a_map_is_charged() {
    let inner = single(2, Arc::new(Int8Array::from(vec![7])));
    assert_eq!(total(&map(vec!["k", "l"], inner)), 2 * 17);
}

#[test]
fn a_run_end_column_inside_a_shared_list_view_is_charged_at_the_views_amplification() {
    let view = list_view(vec![0_i32; 4], vec![1000; 4], thousand_bytes(), None);
    assert_eq!(total(&view), 4 * 17_000);
    let large = list_view(vec![0_i64; 3], vec![1000; 3], thousand_bytes(), None);
    assert_eq!(total(&large), 3 * 17_000);
}

#[test]
fn the_largest_column_is_named_wherever_it_sits_and_plain_columns_are_skipped() {
    let plain: ArrayRef = Arc::new(Int64Array::from(vec![1]));
    let small = single(10, Arc::new(Int8Array::from(vec![7])));
    let large = single(100, Arc::new(Int8Array::from(vec![7])));
    assert_eq!(
        run_end_excess(
            &[("plain", &plain), ("large", &large), ("small", &small)],
            0
        ),
        Some(("large", 1870))
    );
    assert_eq!(run_end_excess(&[("plain", &plain)], 0), None);
}

#[test]
fn columns_are_summed_and_the_largest_is_named() {
    let small = single(10, Arc::new(Int8Array::from(vec![7])));
    let large = single(100, Arc::new(Int8Array::from(vec![7])));
    assert_eq!(
        run_end_excess(&[("small", &small), ("large", &large)], 1869),
        Some(("large", 1870))
    );
    assert_eq!(
        run_end_excess(&[("small", &small), ("large", &large)], 1870),
        None
    );
}

#[test]
fn the_row_cost_of_a_value_type_matches_the_charge_of_one_row() {
    for (values, expected) in [
        (Arc::new(Int8Array::from(vec![7])) as ArrayRef, 17),
        (Arc::new(Int64Array::from(vec![7])) as ArrayRef, 24),
    ] {
        assert_eq!(run_end_row_bytes(values.data_type()), expected);
        assert_eq!(total(&single(1, values)), expected);
    }
    assert_eq!(
        run_end_row_bytes(&DataType::Timestamp(TimeUnit::Second, None)),
        24
    );
}

#[test]
fn a_fixed_size_list_value_is_charged_for_each_element_of_each_repeat() {
    let child: ArrayRef = Arc::new(Int8Array::from(vec![1, 2, 3, 4]));
    let array = runs::<Int32Type>(vec![3, 5], fixed_list(2, child));
    assert_eq!(total(&array), 5 * 12 + 5 * 2 * 9);
}

#[test]
fn a_map_value_is_charged_for_each_entry_of_each_repeat() {
    let values = map(vec!["ab", "c"], Arc::new(Int8Array::from(vec![1, 2])));
    assert_eq!(
        total(&single(3, values)),
        3 * 12 + 3 * 2 * (4 + 9) + 3 * (2 + 1)
    );
}

#[test]
fn a_time_of_day_in_microseconds_is_charged_the_text_the_writer_produces() {
    let time: ArrayRef = Arc::new(Time64MicrosecondArray::from(vec![1]));
    assert_eq!(total(&single(10, time)), 10 * (8 + 8 + 44));
}

#[test]
fn a_list_view_amplification_rounds_up_and_is_at_least_one() {
    let shared = list_view(vec![0_i32, 250], vec![750, 750], thousand_bytes(), None);
    assert_eq!(total(&shared), 2 * 17_000);
    let none: ArrayRef = Arc::new(Int8Array::from(Vec::<i8>::new()));
    let empty = list_view(vec![0_i32], vec![0], none, None);
    assert_eq!(total(&empty), 0);
    let silent = list_view(vec![0_i32, 0], vec![0, 0], thousand_bytes(), None);
    assert_eq!(total(&silent), 17_000);
}

#[test]
fn a_fixed_size_list_of_text_is_charged_for_the_text_of_each_repeat() {
    let child: ArrayRef = Arc::new(StringArray::from(vec!["ab", "c", "def", "g"]));
    let array = runs::<Int32Type>(vec![2, 3], fixed_list(2, child));
    assert_eq!(total(&array), 3 * 12 + 3 * 2 * 4 + 2 * (2 + 1) + (3 + 1));
}

#[test]
fn view_values_with_out_of_line_payloads_are_charged_at_their_full_length() {
    let long = "z".repeat(300);
    let longer = "y".repeat(70_000);
    let text: ArrayRef = Arc::new(StringViewArray::from(vec![
        long.as_str(),
        longer.as_str(),
        "short",
    ]));
    let array = runs::<Int32Type>(vec![2, 5, 6], text);
    assert_eq!(
        total(&array),
        6 * 28 + 2 * (2 * 300) + 3 * (2 * 70_000) + 2 * 5
    );
    let bytes: ArrayRef = Arc::new(BinaryViewArray::from(vec![
        long.as_bytes(),
        longer.as_bytes(),
    ]));
    let array = runs::<Int32Type>(vec![1, 3], bytes);
    assert_eq!(total(&array), 3 * 28 + 2 * 300 + 2 * 2 * 70_000);
}

#[test]
fn a_null_list_view_slot_is_not_charged_for_its_stale_size() {
    let nulls = Some(NullBuffer::from(vec![true, false, false, false]));
    let view = list_view(
        vec![0_i32; 4],
        vec![1000; 4],
        thousand_bytes(),
        nulls.clone(),
    );
    assert_eq!(total(&view), 17_000);
    let large = list_view(vec![0_i64; 4], vec![1000; 4], thousand_bytes(), nulls);
    assert_eq!(total(&large), 17_000);
}
