use super::{expanded_bytes, view_expansion_excess, view_expansion_excess_by_plan};
use arrow::array::{
    Array, ArrayRef, Int64Array, Int8Array, ListViewArray, StringArray, StructArray,
};
use arrow::buffer::{NullBuffer, ScalarBuffer};
use arrow::datatypes::{DataType, Field};
use std::sync::Arc;

fn view_over(
    offsets: Vec<i32>,
    sizes: Vec<i32>,
    values: ArrayRef,
    nulls: Option<NullBuffer>,
) -> ArrayRef {
    Arc::new(ListViewArray::new(
        Arc::new(Field::new("item", values.data_type().clone(), true)),
        ScalarBuffer::from(offsets),
        ScalarBuffer::from(sizes),
        values,
        nulls,
    ))
}

fn ints(len: usize) -> ArrayRef {
    Arc::new(Int64Array::from(vec![7_i64; len]))
}

fn expansion(array: &ArrayRef) -> Option<u128> {
    let mut seen = false;
    let bytes = expanded_bytes(array, 1, &mut seen);
    seen.then_some(bytes)
}

#[test]
fn a_shared_view_costs_the_index_plus_the_child_times_the_amplification() {
    let view = view_over(vec![0, 0], vec![4, 4], ints(4), None);
    assert_eq!(expansion(&view), Some(144));
    assert_eq!(view_expansion_excess(&[("v", &view)], 144), None);
    assert_eq!(
        view_expansion_excess(&[("v", &view)], 143),
        Some(("v", 144))
    );
}

#[test]
fn null_slots_are_not_taken() {
    let nulls = NullBuffer::from(vec![false, false]);
    let view = view_over(vec![0, 0], vec![4, 4], ints(4), Some(nulls));
    assert_eq!(expansion(&view), Some(49));
    assert_eq!(view_expansion_excess(&[("v", &view)], 49), None);
    assert_eq!(view_expansion_excess(&[("v", &view)], 48), Some(("v", 49)));
}

#[test]
fn validity_bitmaps_of_the_view_and_its_child_are_counted() {
    let valid = NullBuffer::from((0..10).map(|i| i != 3).collect::<Vec<_>>());
    let child = Arc::new(Int64Array::new(vec![7; 10].into(), Some(valid)));
    let slots = NullBuffer::from(vec![true, true, false, true]);
    let view = view_over(vec![0, 2, 4, 5], vec![5; 4], child, Some(slots));
    assert_eq!(expansion(&view), Some(32 + 1 + 15 * 8 + 2 * (80 + 2)));
}

#[test]
fn a_text_child_is_charged_its_offsets_and_its_characters() {
    let child = Arc::new(StringArray::from(vec!["abcdef"; 4]));
    let view = view_over(vec![0, 0], vec![4, 4], child, None);
    assert_eq!(expansion(&view), Some(16 + 8 * 8 + 2 * (20 + 24)));
}

#[test]
fn the_amplification_rounds_up() {
    let child = Arc::new(Int8Array::from(vec![0_i8; 8])) as ArrayRef;
    let view = view_over(vec![0, 1, 2], vec![5, 5, 5], child, None);
    assert_eq!(expansion(&view), Some(24 + 15 * 8 + 2 * 8));
}

#[test]
fn the_amplification_is_the_ratio_of_taken_items_not_a_per_slot_size() {
    let child = Arc::new(Int8Array::from(vec![0_i8; 8])) as ArrayRef;
    let uneven = view_over(vec![0, 0], vec![1, 7], child.clone(), None);
    let even = view_over(vec![0, 0], vec![4, 4], child, None);
    let overhead = 2 * 4 + 2 * 4 + 8;
    assert_eq!(expansion(&uneven), Some(overhead + 8 * 8));
    assert_eq!(expansion(&even), expansion(&uneven));
}

#[test]
fn a_view_over_no_values_divides_by_one() {
    let view = view_over(vec![0], vec![0], ints(0), None);
    assert_eq!(expansion(&view), Some(8));
}

#[test]
fn nested_views_multiply_and_a_struct_passes_the_multiplier_through() {
    let inner = nested_view();
    let inner_cost = expansion(&inner).unwrap();
    let outer = view_over(vec![0, 0], vec![4, 4], inner.clone(), None);
    let outer_own = 2 * 4 + 2 * 4;
    assert_eq!(expansion(&outer), Some(outer_own + 8 * 8 + 2 * inner_cost));
    let field = Arc::new(Field::new("s", outer.data_type().clone(), true));
    let wrapped: ArrayRef = Arc::new(StructArray::from(vec![(field, outer.clone())]));
    assert_eq!(expansion(&wrapped), expansion(&outer));
}

#[test]
fn the_total_covers_every_column_and_names_the_first_largest() {
    let small = view_over(vec![0], vec![1], ints(1), None);
    let large = view_over(vec![0, 0], vec![4, 4], ints(4), None);
    let plain: ArrayRef = ints(1000);
    let small_cost = expansion(&small).unwrap();
    let columns = [("small", &small), ("plain", &plain), ("large", &large)];
    let total = small_cost + 144 + 8000;
    assert_eq!(view_expansion_excess(&columns, total as usize), None);
    assert_eq!(
        view_expansion_excess(&columns, total as usize - 1),
        Some(("large", total))
    );
    let tied = [("a", &large), ("b", &large)];
    assert_eq!(view_expansion_excess(&tied, 0), Some(("a", 288)));
}

#[test]
fn a_column_without_views_is_never_refused() {
    let plain: ArrayRef = ints(3);
    assert_eq!(expansion(&plain), None);
    assert_eq!(view_expansion_excess(&[("v", &plain)], 0), None);
}

#[test]
fn large_list_views_are_charged_like_list_views() {
    use arrow::array::LargeListViewArray;
    let child = ints(4);
    let view: ArrayRef = Arc::new(LargeListViewArray::new(
        Arc::new(Field::new("item", DataType::Int64, true)),
        ScalarBuffer::from(vec![0_i64, 0]),
        ScalarBuffer::from(vec![4_i64, 4]),
        child,
        None,
    ));
    assert_eq!(expansion(&view), Some(32 + 8 * 8 + 2 * 32));
}

#[test]
fn a_list_under_a_view_passes_the_multiplier_to_the_views_below_it() {
    use arrow::array::ListArray;
    use arrow::buffer::OffsetBuffer;
    let inner = nested_view();
    let inner_cost = expansion(&inner).unwrap();
    let list: ArrayRef = Arc::new(ListArray::new(
        Arc::new(Field::new("item", inner.data_type().clone(), true)),
        OffsetBuffer::new(ScalarBuffer::from(vec![0_i32, 4])),
        inner,
        None,
    ));
    let outer = view_over(vec![0, 0], vec![1, 1], list, None);
    assert_eq!(expansion(&outer), Some(16 + 16 + 2 * (8 + inner_cost)));
}

fn expansion_at(array: &ArrayRef, multiplier: u128) -> u128 {
    expanded_bytes(array, multiplier, &mut false)
}

fn container_under_two_slots(container: ArrayRef) -> ArrayRef {
    view_over(vec![0, 0], vec![1, 1], container, None)
}

fn nested_view() -> ArrayRef {
    view_over(vec![0, 2, 4, 6], vec![3, 3, 3, 3], ints(10), None)
}

#[test]
fn a_large_list_passes_the_multiplier_to_the_views_below_it() {
    use arrow::array::LargeListArray;
    use arrow::buffer::OffsetBuffer;
    let inner = nested_view();
    let container: ArrayRef = Arc::new(LargeListArray::new(
        Arc::new(Field::new("item", inner.data_type().clone(), true)),
        OffsetBuffer::new(ScalarBuffer::from(vec![0_i64, 4])),
        inner,
        None,
    ));
    assert_eq!(
        expansion(&container_under_two_slots(container)),
        Some(32 + 2 * 304)
    );
}

#[test]
fn a_fixed_size_list_passes_the_multiplier_to_the_views_below_it() {
    use arrow::array::FixedSizeListArray;
    let inner = nested_view();
    let container: ArrayRef = Arc::new(FixedSizeListArray::new(
        Arc::new(Field::new("item", inner.data_type().clone(), true)),
        4,
        inner,
        None,
    ));
    assert_eq!(
        expansion(&container_under_two_slots(container)),
        Some(32 + 2 * 288)
    );
}

#[test]
fn a_map_passes_the_multiplier_to_the_views_below_it() {
    use arrow::array::MapArray;
    use arrow::buffer::OffsetBuffer;
    let inner = nested_view();
    let entries = StructArray::new(
        vec![
            Field::new("key", DataType::Int64, false),
            Field::new("value", inner.data_type().clone(), true),
        ]
        .into(),
        vec![ints(4), inner],
        None,
    );
    let container: ArrayRef = Arc::new(MapArray::new(
        Arc::new(Field::new("entries", entries.data_type().clone(), false)),
        OffsetBuffer::new(ScalarBuffer::from(vec![0_i32, 4])),
        entries,
        None,
        false,
    ));
    assert_eq!(
        expansion(&container_under_two_slots(container)),
        Some(32 + 2 * 328)
    );
}

#[test]
fn every_term_of_the_estimate_saturates_instead_of_wrapping() {
    use arrow::array::NullArray;
    let plain: ArrayRef = ints(3);
    assert_eq!(expansion_at(&plain, 1 << 126), u128::MAX);
    let empty_child: ArrayRef = Arc::new(NullArray::new(4));
    let shared = view_over(vec![0, 0], vec![4, 4], empty_child, None);
    assert_eq!(expansion_at(&shared, u128::MAX), u128::MAX);
    let wide_child: ArrayRef = Arc::new(NullArray::new(1_000_000));
    let wide = view_over(vec![0, 0], vec![1_000_000, 1_000_000], wide_child, None);
    assert_eq!(expansion_at(&wide, 1 << 120), u128::MAX);
    let field = |name| Field::new(name, DataType::Int64, false);
    let pair: ArrayRef = Arc::new(StructArray::new(
        vec![field("a"), field("b")].into(),
        vec![ints(3), ints(3)],
        None,
    ));
    assert_eq!(expansion_at(&pair, u128::MAX), u128::MAX);
}

fn saturating_column() -> ArrayRef {
    use arrow::array::NullArray;
    let slots = 200_000;
    (0..9).fold(Arc::new(NullArray::new(slots)) as ArrayRef, |child, _| {
        view_over(vec![0; slots], vec![slots as i32; slots], child, None)
    })
}

#[test]
fn the_total_over_columns_saturates_instead_of_wrapping() {
    let column = saturating_column();
    assert_eq!(expansion_at(&column, 1), u128::MAX);
    let excess = view_expansion_excess(&[("a", &column), ("b", &column)], 0);
    assert_eq!(excess, Some(("a", u128::MAX)));
}

#[test]
fn a_shared_view_on_the_text_plan_costs_the_text_plus_the_extra_child_copies() {
    let view = view_over(vec![0, 0], vec![4, 4], ints(4), None);
    assert_eq!(
        view_expansion_excess_by_plan(&[], &[("v", &view)], 160),
        None
    );
    assert_eq!(
        view_expansion_excess_by_plan(&[], &[("v", &view)], 159),
        Some(("v", 160))
    );
}

#[test]
fn an_unshared_view_on_the_text_plan_costs_only_the_text() {
    let view = view_over(vec![0, 2], vec![2, 2], ints(4), None);
    assert_eq!(
        view_expansion_excess_by_plan(&[], &[("v", &view)], 64),
        None
    );
    assert_eq!(
        view_expansion_excess_by_plan(&[], &[("v", &view)], 63),
        Some(("v", 64))
    );
}

#[test]
fn text_plan_and_cast_plan_columns_are_summed() {
    let view = view_over(vec![0, 2], vec![2, 2], ints(4), None);
    let cast = view_expansion_excess_by_plan(&[("c", &view)], &[], 0);
    let text = view_expansion_excess_by_plan(&[], &[("t", &view)], 0);
    assert_eq!(
        view_expansion_excess_by_plan(&[("c", &view)], &[("t", &view)], 0),
        Some(("c", cast.unwrap().1 + text.unwrap().1))
    );
}
