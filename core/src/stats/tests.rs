use super::cell::cell_string;
use super::column::{ColumnAcc, DISTINCT_CAP};
use super::order::Order;
use super::source_extremes::source_extremes;
use super::table::StatsAccumulator;
use super::ColumnStats;
use arrow::array::{
    Array, ArrayRef, AsArray, Date32Array, Decimal128Array, Decimal32Array, Decimal64Array,
    DurationSecondArray, Float64Array, Int64Array, ListArray, RecordBatch, StringArray,
};
use arrow::datatypes::{
    DataType, Decimal128Type, Decimal32Type, Decimal64Type, DurationSecondType, Field, Int32Type,
    Schema, TimeUnit,
};
use std::path::Path;
use std::sync::Arc;

fn ordered_stats_of(array: ArrayRef, order: Order) -> ColumnStats {
    let mut acc = ColumnAcc::new(array.data_type(), order);
    acc.observe(array.as_ref());
    acc.finish()
}

fn stats_of(array: ArrayRef) -> ColumnStats {
    ordered_stats_of(array, Order::Natural)
}

#[test]
fn integers_report_nulls_extremes_and_distinct() {
    let stats = stats_of(Arc::new(Int64Array::from(vec![
        Some(3),
        None,
        Some(-1),
        Some(3),
    ])));
    assert_eq!(stats.null_count, Some(1));
    assert_eq!(stats.min.as_deref(), Some("-1"));
    assert_eq!(stats.max.as_deref(), Some("3"));
    assert_eq!(stats.distinct, Some(2));
    assert!(stats.distinct_exact);
}

#[test]
fn an_all_null_column_has_no_extremes_but_a_real_null_count() {
    let stats = stats_of(Arc::new(Int64Array::from(vec![None, None, None])));
    assert_eq!(stats.null_count, Some(3));
    assert_eq!(stats.min, None);
    assert_eq!(stats.max, None);
    assert_eq!(stats.distinct, Some(0));
    assert!(stats.distinct_exact);
}

#[test]
fn nan_is_counted_but_never_becomes_an_extreme() {
    let stats = stats_of(Arc::new(Float64Array::from(vec![
        Some(2.5),
        Some(f64::NAN),
        Some(-0.5),
    ])));
    assert_eq!(stats.min.as_deref(), Some("-0.5"));
    assert_eq!(stats.max.as_deref(), Some("2.5"));
    assert_eq!(stats.distinct, Some(3));
}

#[test]
fn nans_with_different_bits_are_one_distinct_value() {
    let stats = stats_of(Arc::new(Float64Array::from(vec![
        f64::from_bits(0x7ff8_0000_0000_0000),
        f64::from_bits(0xfff8_0000_0000_0000),
        f64::from_bits(0x7ff8_0000_0000_0001),
        1.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ])));
    assert_eq!(stats.distinct, Some(4));
    assert!(stats.distinct_exact);
}

#[test]
fn negative_zero_and_zero_are_one_distinct_value() {
    let stats = stats_of(Arc::new(Float64Array::from(vec![0.0, -0.0, 0.0])));
    assert_eq!(stats.distinct, Some(1));
}

#[test]
fn zero_extremes_are_the_same_in_any_order() {
    for values in [[0.0, -0.0, 1.5], [-0.0, 0.0, 1.5], [1.5, -0.0, 0.0]] {
        let stats = stats_of(Arc::new(Float64Array::from(values.to_vec())));
        assert_eq!(stats.min.as_deref(), Some("0.0"));
        assert_eq!(stats.max.as_deref(), Some("1.5"));
    }
    let stats = stats_of(Arc::new(Float64Array::from(vec![-0.0])));
    assert_eq!(stats.min.as_deref(), Some("0.0"));
    assert_eq!(stats.max.as_deref(), Some("0.0"));
}

#[test]
fn floats_spell_a_positive_exponent_without_a_sign() {
    let array = Float64Array::from(vec![1e22, -1.5e300, 5e-324, 1e-7, 1.5]);
    let cells: Vec<_> = (0..array.len())
        .map(|row| cell_string(&array, row, Path::new("<test>"), "v").unwrap())
        .collect();
    assert_eq!(
        cells,
        ["1e22", "-1.5e300", "5e-324", "1e-7", "1.5"].map(|cell| Some(cell.to_string()))
    );
}

#[test]
fn dates_render_the_way_the_sample_rows_do() {
    let stats = stats_of(Arc::new(Date32Array::from(vec![19737, 19358])));
    assert_eq!(stats.min.as_deref(), Some("2023-01-01"));
    assert_eq!(stats.max.as_deref(), Some("2024-01-15"));
}

#[test]
fn strings_compare_lexicographically() {
    let stats = stats_of(Arc::new(StringArray::from(vec!["pear", "apple", "pear"])));
    assert_eq!(stats.min.as_deref(), Some("apple"));
    assert_eq!(stats.max.as_deref(), Some("pear"));
    assert_eq!(stats.distinct, Some(2));
}

#[test]
fn past_the_cap_the_distinct_count_becomes_a_floor() {
    let values: Vec<i64> = (0..(DISTINCT_CAP as i64 + 50)).collect();
    let stats = stats_of(Arc::new(Int64Array::from(values)));
    assert_eq!(stats.distinct, Some(DISTINCT_CAP as u64));
    assert!(!stats.distinct_exact, "the count is a floor past the cap");
    assert_eq!(stats.min.as_deref(), Some("0"));
    assert_eq!(stats.max.as_deref(), Some("1073"));
}

#[test]
fn a_nested_column_reports_nulls_only() {
    let list =
        ListArray::from_iter_primitive::<Int32Type, _, _>(vec![Some(vec![Some(1), Some(2)]), None]);
    let stats = stats_of(Arc::new(list));
    assert_eq!(stats.null_count, Some(1));
    assert_eq!(stats.min, None, "a list has no scalar ordering");
    assert_eq!(stats.distinct, None, "and no distinct count");
    assert!(!stats.distinct_exact);
}

#[test]
fn the_accumulator_counts_rows_across_batches() {
    let schema = Schema::new(vec![Field::new("n", DataType::Int64, true)]);
    let mut acc = StatsAccumulator::new(&schema, &[]);
    for chunk in [vec![1i64, 2], vec![3, 4, 5]] {
        let batch = RecordBatch::try_new(
            Arc::new(schema.clone()),
            vec![Arc::new(Int64Array::from(chunk)) as ArrayRef],
        )
        .unwrap();
        acc.observe(&batch);
    }
    assert_eq!(acc.rows(), 5);
    let stats = acc.finish();
    assert_eq!(stats[0].max.as_deref(), Some("5"));
    assert_eq!(stats[0].distinct, Some(5));
}

fn text_extremes(values: &[&str], order: Order) -> (Option<String>, Option<String>) {
    let array: ArrayRef = Arc::new(StringArray::from(values.to_vec()));
    let stats = ordered_stats_of(array, order);
    (stats.min, stats.max)
}

#[test]
fn decimal_text_orders_by_value_not_by_characters() {
    let (min, max) = text_extremes(&["10.00", "9.00", "5.00", "20.00"], Order::Decimal);
    assert_eq!(
        (min.as_deref(), max.as_deref()),
        (Some("5.00"), Some("20.00"))
    );
    let (min, max) = text_extremes(&["-5.00", "-1.00", "-3.00"], Order::Decimal);
    assert_eq!(
        (min.as_deref(), max.as_deref()),
        (Some("-5.00"), Some("-1.00"))
    );
    let (min, max) = text_extremes(&["0.50", "-0.50", "0.05", "-0.00"], Order::Decimal);
    assert_eq!(
        (min.as_deref(), max.as_deref()),
        (Some("-0.50"), Some("0.50"))
    );
}

#[test]
fn duration_text_orders_by_length_of_time() {
    let (min, max) = text_extremes(&["PT1M30S", "PT10S", "PT2S", "PT1S"], Order::Duration);
    assert_eq!(
        (min.as_deref(), max.as_deref()),
        (Some("PT1S"), Some("PT1M30S"))
    );
    let (min, max) = text_extremes(&["PT0.25S", "-PT0.0001S", "PT1H", "PT59M"], Order::Duration);
    assert_eq!(
        (min.as_deref(), max.as_deref()),
        (Some("-PT0.0001S"), Some("PT1H"))
    );
}

#[test]
fn unparseable_ordered_text_falls_back_to_text_order() {
    let (min, max) = text_extremes(&["b", "a", "c"], Order::Decimal);
    assert_eq!((min.as_deref(), max.as_deref()), (Some("a"), Some("c")));
    let (min, max) = text_extremes(&["b", "a", "c"], Order::Duration);
    assert_eq!((min.as_deref(), max.as_deref()), (Some("a"), Some("c")));
}

#[test]
fn the_order_hint_follows_the_source_type() {
    use arrow::datatypes::IntervalUnit;
    assert_eq!(Order::of(&DataType::Decimal128(10, 2)), Order::Decimal);
    assert_eq!(Order::of(&DataType::Decimal256(40, 2)), Order::Decimal);
    assert_eq!(
        Order::of(&DataType::Duration(TimeUnit::Second)),
        Order::Duration
    );
    assert_eq!(
        Order::of(&DataType::Interval(IntervalUnit::MonthDayNano)),
        Order::Natural
    );
    assert_eq!(Order::of(&DataType::Utf8), Order::Natural);
}

#[test]
fn source_extremes_pick_by_unscaled_value() {
    let decimals: ArrayRef = Arc::new(
        Decimal128Array::from(vec![1000, 900, -2000, 500])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    );
    let (lo, hi) = source_extremes(&decimals).unwrap();
    assert_eq!(lo.as_primitive::<Decimal128Type>().value(0), -2000);
    assert_eq!(hi.as_primitive::<Decimal128Type>().value(0), 1000);
    let narrow: ArrayRef = Arc::new(
        Decimal32Array::from(vec![1000, 900, -2000, 500])
            .with_precision_and_scale(9, 2)
            .unwrap(),
    );
    let (lo, hi) = source_extremes(&narrow).unwrap();
    assert_eq!(lo.as_primitive::<Decimal32Type>().value(0), -2000);
    assert_eq!(hi.as_primitive::<Decimal32Type>().value(0), 1000);
    let medium: ArrayRef = Arc::new(
        Decimal64Array::from(vec![1000, 900, -2000, 500])
            .with_precision_and_scale(18, 2)
            .unwrap(),
    );
    let (lo, hi) = source_extremes(&medium).unwrap();
    assert_eq!(lo.as_primitive::<Decimal64Type>().value(0), -2000);
    assert_eq!(hi.as_primitive::<Decimal64Type>().value(0), 1000);
    let seconds: ArrayRef = Arc::new(DurationSecondArray::from(vec![10, -2, 90]));
    let (lo, hi) = source_extremes(&seconds).unwrap();
    assert_eq!(lo.as_primitive::<DurationSecondType>().value(0), -2);
    assert_eq!(hi.as_primitive::<DurationSecondType>().value(0), 90);
    assert!(source_extremes(&(Arc::new(Int64Array::from(vec![1])) as ArrayRef)).is_none());
}
