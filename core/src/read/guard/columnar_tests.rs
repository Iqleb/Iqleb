use std::path::Path;
use std::sync::Arc;

use arrow::array::{
    Array, ArrayRef, BinaryArray, BinaryViewArray, BooleanArray, DictionaryArray,
    FixedSizeListArray, GenericListArray, Int32Array, LargeBinaryArray, LargeListViewArray,
    LargeStringArray, ListViewArray, MapArray, OffsetSizeTrait, RecordBatch, StringArray,
    StringViewArray, StructArray, UnionArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Fields, Int32Type, Schema, UnionFields};

use super::*;
use crate::convert::admission::MAX_BATCH_BYTES;

const LIMIT: u64 = 1 << 20;

fn batch_of(column: ArrayRef) -> RecordBatch {
    let schema = Schema::new(vec![Field::new("c", column.data_type().clone(), true)]);
    RecordBatch::try_new(Arc::new(schema), vec![column]).unwrap()
}

fn keyed(keys: impl Into<Int32Array>, values: ArrayRef) -> ArrayRef {
    Arc::new(DictionaryArray::<Int32Type>::try_new(keys.into(), values).unwrap())
}

fn dictionary(keys: Vec<i32>, values: Vec<&str>) -> ArrayRef {
    keyed(keys, Arc::new(StringArray::from(values)))
}

fn list<O: OffsetSizeTrait>(offsets: Vec<O>, values: ArrayRef) -> ArrayRef {
    let field = Arc::new(Field::new("item", values.data_type().clone(), true));
    let offsets = OffsetBuffer::new(offsets.into());
    Arc::new(GenericListArray::<O>::new(field, offsets, values, None))
}

#[test]
fn a_split_keeps_every_span_within_the_charge_and_refuses_a_row_above_it() {
    assert_eq!(
        split_within_charge(&[5, 5, 5], 10),
        Ok(vec![(0, 2), (2, 1)])
    );
    assert_eq!(split_within_charge(&[5, 5], 10), Ok(vec![(0, 2)]));
    assert_eq!(split_within_charge(&[10, 10], 10), Ok(vec![(0, 1), (1, 1)]));
    assert_eq!(split_within_charge(&[10, 11], 10), Err(11));
    assert_eq!(split_within_charge(&[], 10), Ok(vec![]));
}

#[test]
fn a_dictionary_row_costs_the_length_of_the_value_it_refers_to() {
    let batch = batch_of(dictionary(vec![0, 1, 0, 0], vec!["abcde", "x"]));
    assert_eq!(expansion_row_costs(&batch), vec![9, 5, 9, 9]);
}

#[test]
fn a_list_of_dictionary_values_charges_every_element_by_the_value_it_refers_to() {
    let child = dictionary(vec![0, 1, 0, 0, 0, 1], vec!["abcdefghij", "x"]);
    let small = batch_of(list(vec![0_i32, 2, 4, 6], child.clone()));
    assert_eq!(expansion_row_costs(&small), vec![19, 28, 19]);
    let large = batch_of(list(vec![0_i64, 2, 4, 6], child));
    assert_eq!(expansion_row_costs(&large), vec![19, 28, 19]);
}

#[test]
fn a_plain_column_has_no_expansion_and_a_total_cost() {
    let batch = batch_of(Arc::new(StringArray::from(vec!["abc", "de"])));
    assert_eq!(expansion_row_costs(&batch), vec![0, 0]);
    assert_eq!(total(batch.column(0).clone()), 5 + 8);
}

#[test]
fn a_shrunk_batch_is_sliced_and_a_row_above_the_charge_is_refused() {
    let wide = "a".repeat(LIMIT as usize / 2);
    let batch = batch_of(dictionary(vec![0, 0, 0], vec![wide.as_str()]));
    let parts = shrunk_batches(Path::new("t.arrow"), batch, LIMIT).unwrap();
    assert_eq!(
        parts.iter().map(RecordBatch::num_rows).collect::<Vec<_>>(),
        vec![1, 1, 1]
    );

    let too_wide = "a".repeat(LIMIT as usize);
    let batch = batch_of(dictionary(vec![0], vec![too_wide.as_str()]));
    let error = shrunk_batches(Path::new("t.arrow"), batch, LIMIT).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn a_small_batch_passes_through_unsliced() {
    let batch = batch_of(dictionary(vec![0; 100], vec!["abc"]));
    let parts = shrunk_batches(Path::new("t.arrow"), batch, LIMIT).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].num_rows(), 100);
}

#[test]
fn the_batch_charge_is_half_the_share_between_half_a_pipeline_batch_and_the_string_offset_limit() {
    let floor = (MAX_BATCH_BYTES / 2) as u64;
    let cap = i32::MAX as u64;
    assert_eq!(charge_limit_of(0), floor);
    assert_eq!(charge_limit_of(2 * floor), floor);
    assert_eq!(charge_limit_of(2 * floor + 2), floor + 1);
    assert_eq!(charge_limit_of(1 << 30), 1 << 29);
    assert_eq!(charge_limit_of(2 * cap), cap);
    assert_eq!(charge_limit_of(2 * cap - 2), cap - 1);
    assert_eq!(charge_limit_of(2 * cap + 2), cap);
    assert_eq!(charge_limit_of(u64::MAX), cap);
}

#[test]
fn a_batch_whose_rows_sum_to_exactly_the_charge_stays_one_batch() {
    let batch = batch_of(dictionary(vec![0, 0], vec!["abcd"]));
    let at = shrunk_batches(Path::new("t.arrow"), batch.clone(), 16).unwrap();
    assert_eq!(at.len(), 1);
    let below = shrunk_batches(Path::new("t.arrow"), batch, 15).unwrap();
    assert_eq!(below.len(), 2);
}

fn total(column: ArrayRef) -> u64 {
    row_costs(&column, Cost::Total).into_iter().sum()
}

#[test]
fn every_variable_width_type_costs_its_bytes_plus_its_offsets_or_views() {
    assert_eq!(
        total(Arc::new(BinaryArray::from_vec(vec![b"ab", b"cde"]))),
        5 + 8
    );
    assert_eq!(
        total(Arc::new(LargeStringArray::from(vec!["ab", "cde"]))),
        5 + 16
    );
    assert_eq!(
        total(Arc::new(LargeBinaryArray::from_vec(vec![b"ab", b"cde"]))),
        5 + 16
    );
    assert_eq!(
        total(Arc::new(StringViewArray::from(vec!["ab", "cde"]))),
        5 + 32
    );
    assert_eq!(
        total(Arc::new(BinaryViewArray::from(vec![
            b"ab" as &[u8],
            b"cde"
        ]))),
        5 + 32
    );
    assert_eq!(total(Arc::new(Int32Array::from(vec![1, 2, 3]))), 12);
}

#[test]
fn an_empty_plain_batch_is_kept_as_one_batch() {
    let batch = batch_of(Arc::new(StringArray::from(Vec::<&str>::new())));
    let parts = shrunk_batches(Path::new("t.arrow"), batch, 1).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].num_rows(), 0);
}

#[test]
fn a_fixed_size_list_of_dictionary_values_charges_each_row_by_its_own_elements() {
    let child = dictionary(vec![0, 1, 0, 0, 1, 1], vec!["abcdefghij", "x"]);
    let field = Arc::new(Field::new("item", child.data_type().clone(), true));
    let list: ArrayRef = Arc::new(FixedSizeListArray::new(field, 2, child, None));
    assert_eq!(expansion_row_costs(&batch_of(list)), vec![19, 28, 10]);
}

#[test]
fn a_map_with_dictionary_values_charges_each_row_by_its_own_entries() {
    let keys: ArrayRef = Arc::new(StringArray::from(vec!["a", "b", "c", "d", "e"]));
    let values = dictionary(vec![0, 1, 0, 0, 1], vec!["abcdefghij", "x"]);
    let entry_fields = Fields::from(vec![
        Field::new("keys", DataType::Utf8, false),
        Field::new("values", values.data_type().clone(), true),
    ]);
    let entries = StructArray::new(entry_fields, vec![keys, values], None);
    let field = Arc::new(Field::new("entries", entries.data_type().clone(), false));
    let offsets = OffsetBuffer::new(vec![0, 1, 3, 5].into());
    let map: ArrayRef = Arc::new(MapArray::new(field, offsets, entries, None, false));
    assert_eq!(expansion_row_costs(&batch_of(map)), vec![14, 19, 19]);
}

fn dictionary_of(values: ArrayRef) -> ArrayRef {
    keyed(vec![2, 1, 0], values)
}

#[test]
fn a_dictionary_row_costs_the_value_it_refers_to_whatever_the_value_type_and_position() {
    let binary = dictionary_of(Arc::new(BinaryArray::from_vec(vec![
        b"a", b"bcd", b"efghi",
    ])));
    assert_eq!(expansion_row_costs(&batch_of(binary)), vec![9, 7, 5]);
    let large_text = dictionary_of(Arc::new(LargeStringArray::from(vec!["a", "bcd", "efghi"])));
    assert_eq!(expansion_row_costs(&batch_of(large_text)), vec![13, 11, 9]);
    let large_binary = dictionary_of(Arc::new(LargeBinaryArray::from_vec(vec![
        b"a", b"bcd", b"efghi",
    ])));
    assert_eq!(
        expansion_row_costs(&batch_of(large_binary)),
        vec![13, 11, 9]
    );
}

#[test]
fn a_run_of_booleans_inside_a_list_costs_one_bit_each_rounded_up_to_bytes() {
    let values: ArrayRef = Arc::new(BooleanArray::from(vec![true; 33]));
    let list = list(vec![0_i32, 16, 25, 33], values);
    assert_eq!(row_costs(&list, Cost::Total), vec![2 + 4, 2 + 4, 1 + 4]);
}

fn union_of(rows: usize) -> ArrayRef {
    let ints: ArrayRef = Arc::new(Int32Array::from(vec![1; rows]));
    let ids = arrow::buffer::ScalarBuffer::from(vec![0i8; rows]);
    Arc::new(
        UnionArray::try_new(
            UnionFields::try_new(vec![0i8], vec![Field::new("i", DataType::Int32, false)]).unwrap(),
            ids,
            None,
            vec![ints],
        )
        .unwrap(),
    )
}

#[test]
fn a_type_without_a_fixed_width_costs_its_memory_per_row() {
    for rows in [1usize, 4] {
        let union = union_of(rows);
        let memory = union.get_array_memory_size() as u64;
        assert_eq!(total(union), memory / rows as u64 * rows as u64);
    }
}

#[test]
fn a_null_dictionary_key_costs_nothing_whatever_value_sits_at_index_zero() {
    let values: ArrayRef = Arc::new(StringArray::from(vec!["abcdefghij", "x"]));
    let column = keyed(vec![Some(1), None, Some(0)], values);
    assert_eq!(expansion_row_costs(&batch_of(column)), vec![5, 0, 14]);
}

#[test]
fn an_empty_batch_with_a_dictionary_column_is_kept_as_one_batch() {
    let batch = batch_of(dictionary(Vec::new(), vec!["abc"]));
    let parts = shrunk_batches(Path::new("t.arrow"), batch, 1).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].num_rows(), 0);
}

#[test]
fn a_batch_without_dictionary_columns_is_passed_through_untouched() {
    let batch = batch_of(Arc::new(StringArray::from(vec!["abc", "de", "f"])));
    let parts = shrunk_batches(Path::new("t.arrow"), batch.clone(), 1).unwrap();
    assert_eq!(parts.len(), 1);
    assert!(Arc::ptr_eq(parts[0].column(0), batch.column(0)));
}

#[test]
fn an_empty_child_of_an_untyped_list_costs_nothing() {
    let list = list(vec![0_i32, 0, 0], union_of(0));
    assert_eq!(row_costs(&list, Cost::Total), vec![4, 4]);
}

fn evaluations(batches: usize, mut cost: impl FnMut()) -> usize {
    VALUE_COSTS.with(|costs| costs.set(0));
    for _ in 0..batches {
        cost();
    }
    VALUE_COSTS.with(std::cell::Cell::get)
}

fn value_costs_for(dictionary_size: usize, batches: usize) -> usize {
    let values: Vec<String> = (0..dictionary_size).map(|i| format!("v{i}")).collect();
    let keys: Vec<i32> = (0..8).map(|row| (row % dictionary_size) as i32).collect();
    let array = dictionary(keys, values.iter().map(String::as_str).collect());
    evaluations(batches, || {
        expansion_row_costs(&batch_of(array.clone()));
    })
}

#[test]
fn dictionary_costing_scales_with_batches_and_not_with_the_dictionary() {
    let small = value_costs_for(16, 4);
    assert_eq!(small, 4 * 8);
    assert_eq!(value_costs_for(16, 32), 8 * small);
    assert_eq!(value_costs_for(100_000, 4), small);
    assert_eq!(value_costs_for(100_000, 32), 8 * small);
}

#[test]
fn a_dictionary_of_lists_costs_every_element_of_the_list_it_refers_to() {
    let items = Arc::new(StringArray::from(vec!["ab", "c", "d", "e"]));
    let column = keyed(vec![1, 0, 1], list(vec![0_i32, 1, 4], items));
    assert_eq!(
        row_costs(&column, Cost::Expansion),
        row_costs(&column, Cost::Total)
    );
    assert_eq!(row_costs(&column, Cost::Total), vec![19, 10, 19]);
}

fn pair_offsets(size: usize) -> Vec<i32> {
    (0..=size as i32).map(|i| i * 2).collect()
}

fn list_values(size: usize) -> ArrayRef {
    let items: Vec<String> = (0..size * 2).map(|i| format!("s{i}")).collect();
    list(pair_offsets(size), Arc::new(StringArray::from(items)))
}

fn struct_values(size: usize) -> ArrayRef {
    let items: Vec<String> = (0..size).map(|i| format!("s{i}")).collect();
    let field = Arc::new(Field::new("a", DataType::Utf8, true));
    Arc::new(StructArray::new(
        Fields::from(vec![field]),
        vec![Arc::new(StringArray::from(items)) as ArrayRef],
        None,
    ))
}

fn map_values(size: usize) -> ArrayRef {
    let items: Vec<String> = (0..size * 2).map(|i| format!("s{i}")).collect();
    let entries = StructArray::new(
        Fields::from(vec![
            Field::new("k", DataType::Utf8, false),
            Field::new("v", DataType::Utf8, true),
        ]),
        vec![
            Arc::new(StringArray::from(items.clone())) as ArrayRef,
            Arc::new(StringArray::from(items)) as ArrayRef,
        ],
        None,
    );
    let field = Arc::new(Field::new("entries", entries.data_type().clone(), false));
    let offsets = OffsetBuffer::new(pair_offsets(size).into());
    Arc::new(MapArray::new(field, offsets, entries, None, false))
}

fn list_of_dictionary_values(size: usize) -> ArrayRef {
    let inner = dictionary(
        (0..size * 2).map(|i| (i % 2) as i32).collect(),
        vec!["abcdefghij", "x"],
    );
    list(pair_offsets(size), inner)
}

fn nested_value_costs_for(values: fn(usize) -> ArrayRef, size: usize, batches: usize) -> usize {
    let keys: Vec<i32> = (0..8).map(|row| row % 4).collect();
    let array = keyed(keys, values(size));
    evaluations(batches, || {
        expansion_row_costs(&batch_of(array.clone()));
    })
}

#[test]
fn nested_dictionary_values_are_costed_for_the_referenced_keys_only() {
    let shapes: [fn(usize) -> ArrayRef; 4] = [
        list_values,
        struct_values,
        map_values,
        list_of_dictionary_values,
    ];
    for values in shapes {
        let small = nested_value_costs_for(values, 16, 4);
        assert!(small > 0);
        assert_eq!(nested_value_costs_for(values, 100_000, 4), small);
        assert_eq!(nested_value_costs_for(values, 16, 32), 8 * small);
        assert_eq!(nested_value_costs_for(values, 100_000, 32), 8 * small);
    }
}

#[test]
fn a_dictionary_of_lists_of_dictionary_values_costs_each_element_by_the_value_it_refers_to() {
    let column = keyed(vec![1, 0, 1], list_of_dictionary_values(3));
    assert_eq!(row_costs(&column, Cost::Total), vec![23, 23, 23]);
}

#[test]
fn a_nested_value_referenced_by_many_rows_is_costed_once() {
    let shapes: [fn(usize) -> ArrayRef; 3] =
        [list_values, struct_values, list_of_dictionary_values];
    for values in shapes {
        let once = keyed(vec![3], values(16));
        let many = keyed(vec![3; 64], values(16));
        let single = evaluations(1, || {
            expansion_row_costs(&batch_of(once.clone()));
        });
        let repeated = evaluations(1, || {
            expansion_row_costs(&batch_of(many.clone()));
        });
        assert!(single > 0);
        assert_eq!(repeated, single);
    }
}

#[test]
fn a_sliced_list_or_map_is_costed_for_its_own_rows_only() {
    let shapes: [fn(usize) -> ArrayRef; 3] = [list_values, map_values, list_of_dictionary_values];
    for values in shapes {
        let small = evaluations(1, || {
            row_costs(&values(16).slice(8, 1), Cost::Total);
        });
        let large = evaluations(1, || {
            row_costs(&values(100_000).slice(50_000, 1), Cost::Total);
        });
        assert!(small > 0);
        assert_eq!(large, small);
    }
}

fn list_view_dictionary(entries: usize, large: bool) -> ArrayRef {
    let field = Arc::new(Field::new("item", DataType::Int32, true));
    let items = Arc::new(Int32Array::from_iter_values(0..entries as i32));
    let values: ArrayRef = if large {
        Arc::new(LargeListViewArray::new(
            field,
            (0..entries as i64).collect::<Vec<_>>().into(),
            vec![1i64; entries].into(),
            items,
            None,
        ))
    } else {
        Arc::new(ListViewArray::new(
            field,
            (0..entries as i32).collect::<Vec<_>>().into(),
            vec![1i32; entries].into(),
            items,
            None,
        ))
    };
    keyed(vec![0, 1, 2, 3], values)
}

#[test]
fn a_dictionary_of_list_views_is_charged_for_the_values_its_keys_refer_to_and_not_the_whole_dictionary(
) {
    for large in [false, true] {
        let batch = batch_of(list_view_dictionary(1_000_000, large));
        let costs = row_costs(batch.column(0), Cost::Total);
        assert_eq!(costs.len(), 4);
        assert!(costs.iter().all(|cost| *cost < 64), "{costs:?}");
        let parts = shrunk_batches(Path::new("t.arrow"), batch, 1 << 20).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].num_rows(), 4);
    }
}
