use super::super::footer::footer_metadata_region;
use super::super::schema_depth::schema_shape;
use super::support::{schema_element, uleb};
use arrow::array::{ArrayRef, Int64Array, ListArray, StructArray};
use arrow::datatypes::{DataType, Field, Int64Type, Schema};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use std::sync::Arc;

fn file_of(columns: Vec<(Field, ArrayRef)>, rows: usize) -> Vec<u8> {
    let (fields, arrays): (Vec<Field>, Vec<ArrayRef>) = columns.into_iter().unzip();
    let schema = Arc::new(Schema::new(fields));
    let mut out = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut out, schema.clone(), None).unwrap();
    if rows > 0 {
        writer
            .write(&RecordBatch::try_new(schema, arrays).unwrap())
            .unwrap();
    }
    writer.close().unwrap();
    out
}

fn ints(rows: usize) -> ArrayRef {
    Arc::new(Int64Array::from(vec![1; rows]))
}

fn shape_of(bytes: &[u8]) -> (u64, u64, i64) {
    let shape = schema_shape(footer_metadata_region(bytes).unwrap()).unwrap();
    assert!(shape.fault.is_none());
    (shape.leaves, shape.groups, shape.rows)
}

#[test]
fn flat_columns_are_leaves_and_the_root_is_not_counted() {
    let columns = (0..5)
        .map(|i| (Field::new(format!("c{i}"), DataType::Int64, true), ints(3)))
        .collect();
    assert_eq!(shape_of(&file_of(columns, 3)), (5, 0, 3));
}

#[test]
fn a_struct_and_a_list_add_their_groups() {
    let inner = Arc::new(Field::new("a", DataType::Int64, true));
    let record = Field::new("s", DataType::Struct(vec![inner.clone()].into()), true);
    let record_values: ArrayRef = Arc::new(StructArray::from(vec![(inner, ints(2))]));
    let list_values: ArrayRef = Arc::new(ListArray::from_iter_primitive::<Int64Type, _, _>(vec![
        Some(vec![Some(1)]),
        Some(vec![Some(2)]),
    ]));
    let list = Field::new("l", list_values.data_type().clone(), true);
    let bytes = file_of(vec![(record, record_values), (list, list_values)], 2);
    assert_eq!(shape_of(&bytes), (2, 3, 2));
}

#[test]
fn a_file_without_rows_reports_zero_rows() {
    let columns = vec![(Field::new("c", DataType::Int64, true), ints(0))];
    assert_eq!(shape_of(&file_of(columns, 0)), (1, 0, 0));
}

fn schema_field(leaves: usize, declared: i32, long_header: bool) -> Vec<u8> {
    let mut out = if long_header {
        vec![0x09, 0x04]
    } else {
        vec![0x29]
    };
    out.extend([0xF0 | 0x0C]);
    uleb(leaves as u64 + 1, &mut out);
    out.extend(schema_element("root", declared));
    for index in 0..leaves {
        out.extend(schema_element(&format!("c{index}"), 0));
    }
    out
}

fn rows_field(rows: i64, delta: u8) -> Vec<u8> {
    let mut out = vec![delta << 4 | 0x06];
    uleb((rows << 1) as u64, &mut out);
    out
}

fn footer_of(rows_first: bool, leaves: usize, declared: i32) -> Vec<u8> {
    let mut body = Vec::new();
    if rows_first {
        body.extend(rows_field(7, 3));
        body.extend(schema_field(leaves, declared, true));
    } else {
        body.extend(schema_field(leaves, declared, false));
        body.extend(rows_field(7, 1));
    }
    body.push(0);
    body
}

#[test]
fn the_counts_do_not_depend_on_whether_the_row_count_precedes_the_schema() {
    for rows_first in [false, true] {
        let shape = schema_shape(&footer_of(rows_first, 40, 40)).unwrap();
        assert!(shape.fault.is_none());
        assert_eq!((shape.leaves, shape.groups, shape.rows), (40, 0, 7));
    }
}

#[test]
fn an_inconsistent_schema_is_found_whether_or_not_the_row_count_precedes_it() {
    for rows_first in [false, true] {
        let shape = schema_shape(&footer_of(rows_first, 40, 41)).unwrap();
        assert!(matches!(
            shape.fault,
            Some(super::super::schema_depth::SchemaFault::Inconsistent)
        ));
    }
}

fn row_groups_field(rows: &[i64], delta: u8) -> Vec<u8> {
    let mut out = vec![delta << 4 | 0x09, (rows.len() as u8) << 4 | 0x0C];
    for count in rows {
        out.push(0x36);
        uleb(((*count << 1) ^ (*count >> 63)) as u64, &mut out);
        out.push(0);
    }
    out
}

fn rows_with(file_rows: i64, group_rows: &[i64]) -> i64 {
    let mut body = schema_field(10, 10, false);
    body.extend(rows_field(file_rows, 1));
    body.extend(row_groups_field(group_rows, 1));
    body.push(0);
    schema_shape(&body).unwrap().rows
}

#[test]
fn a_zero_file_row_count_takes_the_rows_of_its_row_groups() {
    assert_eq!(rows_with(0, &[0, 5, 2]), 7);
}

#[test]
fn row_groups_that_hold_no_rows_leave_the_row_count_at_zero() {
    assert_eq!(rows_with(0, &[0]), 0);
}

#[test]
fn the_larger_of_the_file_row_count_and_the_row_group_rows_is_kept() {
    assert_eq!(rows_with(9, &[2]), 9);
}

#[test]
fn a_repeated_schema_list_is_counted_once() {
    let mut body = schema_field(3, 3, false);
    body.extend(schema_field(5, 5, true));
    body.push(0);
    let shape = schema_shape(&body).unwrap();
    assert_eq!((shape.leaves, shape.groups), (3, 0));
}

#[test]
fn a_repeated_row_count_is_read_once() {
    let mut body = schema_field(3, 3, false);
    body.extend(rows_field(4, 1));
    body.extend([0x06, 0x06]);
    uleb(40 << 1, &mut body);
    body.extend(row_groups_field(&[1], 1));
    body.push(0);
    assert_eq!(schema_shape(&body).unwrap().rows, 4);
}

#[test]
fn a_repeated_row_group_list_is_read_once() {
    let mut body = schema_field(3, 3, false);
    body.extend(row_groups_field(&[1], 2));
    body.extend([0x09, 0x08, 0x1C, 0x36]);
    uleb(100 << 1, &mut body);
    body.push(0);
    body.extend([0x06, 0x06, 0x00]);
    body.push(0);
    assert_eq!(schema_shape(&body).unwrap().rows, 1);
}

#[test]
fn the_bytes_of_every_name_below_the_root_are_counted() {
    let shape = schema_shape(&footer_of(false, 40, 40)).unwrap();
    assert_eq!(shape.name_bytes, 110);
}

#[test]
fn a_row_group_with_a_negative_row_count_adds_nothing() {
    assert_eq!(rows_with(0, &[-5, 7]), 7);
}

#[test]
fn a_schema_fault_is_reported_without_reading_what_follows_it() {
    let mut body = vec![0x29, 0x2C];
    body.extend(schema_element("root", 5));
    body.extend([0xFF; 12]);
    let shape = schema_shape(&body).unwrap();
    assert!(matches!(
        shape.fault,
        Some(super::super::schema_depth::SchemaFault::Inconsistent)
    ));
}

#[test]
fn the_scan_stops_once_it_has_the_schema_the_row_count_and_the_row_groups() {
    let mut body = schema_field(3, 3, false);
    body.extend(rows_field(4, 1));
    body.extend(row_groups_field(&[1], 1));
    body.push(0x19);
    let shape = schema_shape(&body).unwrap();
    assert_eq!((shape.leaves, shape.rows), (3, 4));
}

#[test]
fn the_field_numbering_resumes_after_the_row_groups() {
    let mut body = vec![0x49, 0x1C, 0x19, 0x0C, 0x00];
    body.extend([0x19, 0x1C, 0x18, 0x01, b'k', 0x00]);
    body.extend(schema_field(3, 3, true));
    body.extend([0x06, 0x06, 0x00]);
    body.push(0);
    let shape = schema_shape(&body).unwrap();
    assert_eq!((shape.leaves, shape.rows), (3, 0));
}

#[test]
fn row_group_row_counts_that_overflow_stay_at_the_largest_count() {
    let mut body = schema_field(3, 3, false);
    body.extend(rows_field(0, 1));
    body.extend(row_groups_field(&[i64::MAX, 1], 1));
    body.push(0);
    assert_eq!(schema_shape(&body).unwrap().rows, i64::MAX);
}
