use super::support::*;
use super::*;
use arrow::array::ListArray;
use arrow::datatypes::Int32Type;

fn list(items: Vec<Option<i32>>) -> ArrayRef {
    let lists = vec![Some(items)];
    Arc::new(ListArray::from_iter_primitive::<Int32Type, _, _>(lists))
}

#[test]
fn nested_lengths_are_part_of_the_digest() {
    use arrow::array::{Int32Builder, MapBuilder, StructArray};
    let pair = |first: ArrayRef, second: ArrayRef| {
        let fields = [
            Arc::new(Field::new("a", first.data_type().clone(), true)),
            Arc::new(Field::new("b", second.data_type().clone(), true)),
        ];
        Arc::new(StructArray::from(vec![
            (fields[0].clone(), first),
            (fields[1].clone(), second),
        ])) as ArrayRef
    };
    let split_after_two = pair(list(vec![Some(1), Some(1)]), list(vec![]));
    let split_after_one = pair(list(vec![Some(1)]), list(vec![Some(1)]));
    assert!(differs(split_after_two, split_after_one));

    let map = |entries: usize| {
        let mut builder = MapBuilder::new(None, Int32Builder::new(), Int32Builder::new());
        for _ in 0..entries {
            builder.keys().append_value(1);
            builder.values().append_value(1);
        }
        builder.append(true).unwrap();
        Arc::new(builder.finish()) as ArrayRef
    };
    assert!(differs(pair(map(2), map(0)), pair(map(1), map(1))));
}

#[test]
fn nested_types_compare_by_item_nullability_field_names_and_list_family() {
    use arrow::datatypes::DataType::{FixedSizeList, LargeList, List, Struct};
    let nullable = Arc::new(Field::new("item", DataType::Int32, true));
    let required = Arc::new(Field::new("item", DataType::Int32, false));
    assert_ne!(
        super::logical_type(&List(nullable.clone())),
        super::logical_type(&List(required))
    );
    assert_eq!(
        super::logical_type(&List(nullable.clone())),
        super::logical_type(&LargeList(nullable.clone()))
    );
    assert_ne!(
        super::logical_type(&FixedSizeList(nullable.clone(), 1)),
        super::logical_type(&FixedSizeList(nullable, 2))
    );
    let named = |name: &str| Struct(vec![Field::new(name, DataType::Int32, true)].into());
    assert_ne!(
        super::logical_type(&named("x")),
        super::logical_type(&named("y"))
    );
}

#[test]
fn a_null_moved_inside_a_list_differs() {
    let first = list(vec![None, Some(1), Some(1)]);
    let last = list(vec![Some(1), Some(1), None]);
    assert!(differs(first, last));
}

#[test]
fn lists_of_lists_split_differently_differ() {
    use arrow::array::{Int32Builder, ListBuilder};
    let nested = |outer: &[&[i32]]| {
        let mut builder = ListBuilder::new(ListBuilder::new(Int32Builder::new()));
        for inner in outer {
            for value in *inner {
                builder.values().values().append_value(*value);
            }
            builder.values().append(true);
        }
        builder.append(true);
        Arc::new(builder.finish()) as ArrayRef
    };
    assert!(differs(nested(&[&[1, 2], &[3]]), nested(&[&[1], &[2, 3]])));
    assert!(differs(nested(&[&[1, 1], &[]]), nested(&[&[1], &[1]])));
    assert!(differs(nested(&[&[0, 1], &[]]), nested(&[&[0], &[1]])));
}

#[test]
fn a_struct_corrupted_in_a_later_child_differs() {
    use arrow::array::StructArray;
    let triple = |a: i32, b: i32, c: i32| {
        let column = |value: i32| Arc::new(Int32Array::from(vec![value])) as ArrayRef;
        Arc::new(StructArray::from(vec![
            (Arc::new(Field::new("a", DataType::Int32, true)), column(a)),
            (Arc::new(Field::new("b", DataType::Int32, true)), column(b)),
            (Arc::new(Field::new("c", DataType::Int32, true)), column(c)),
        ])) as ArrayRef
    };
    assert!(!differs(triple(1, 2, 3), triple(1, 2, 3)));
    assert!(differs(triple(1, 2, 3), triple(9, 2, 3)));
    assert!(differs(triple(1, 2, 3), triple(1, 9, 3)));
    assert!(differs(triple(1, 2, 3), triple(1, 2, 9)));
    assert!(differs(triple(1, 2, 3), triple(1, 3, 2)));
}

#[test]
fn maps_with_shifted_keys_and_values_differ() {
    use arrow::array::{Int32Builder, MapBuilder};
    let map = |entries: &[(i32, i32)]| {
        let mut builder = MapBuilder::new(None, Int32Builder::new(), Int32Builder::new());
        for (key, value) in entries {
            builder.keys().append_value(*key);
            builder.values().append_value(*value);
        }
        builder.append(true).unwrap();
        Arc::new(builder.finish()) as ArrayRef
    };
    assert!(!differs(map(&[(1, 2), (3, 4)]), map(&[(1, 2), (3, 4)])));
    assert!(differs(map(&[(1, 2), (3, 4)]), map(&[(1, 3), (2, 4)])));
    assert!(differs(map(&[(1, 2), (3, 4)]), map(&[(2, 1), (4, 3)])));
    assert!(differs(map(&[(1, 2), (3, 4)]), map(&[(1, 2)])));
    assert!(differs(map(&[(1, 1), (1, 1)]), map(&[(1, 1)])));
}
