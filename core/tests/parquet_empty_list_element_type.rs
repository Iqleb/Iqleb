use crate::common::parquet_footer::{csv_of, refooted, refusal_of, Thrift};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::sync::Arc;

const ROW_GROUPS: i16 = 4;
const KEY_VALUE_METADATA: i16 = 5;
const COLUMN_ORDERS: i16 = 7;
const SCHEMA: i16 = 2;

fn zero_row_file() -> Vec<u8> {
    let schema = Arc::new(
        parse_message_type("message m { optional double a; optional double b; }").unwrap(),
    );
    let properties = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new(
            "pandas".to_string(),
            "{}".to_string(),
        )]))
        .build();
    let mut bytes = Vec::new();
    SerializedFileWriter::new(&mut bytes, schema, Arc::new(properties))
        .unwrap()
        .close()
        .unwrap();
    bytes
}

fn arrow_zero_row_file() -> Vec<u8> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("a", DataType::LargeUtf8, true),
        Field::new("t", DataType::Timestamp(TimeUnit::Nanosecond, None), true),
    ]));
    let mut bytes = Vec::new();
    ArrowWriter::try_new(&mut bytes, schema, None)
        .unwrap()
        .close()
        .unwrap();
    bytes
}

fn arrow_types(bytes: &[u8]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = crate::common::write_file(dir.path(), "in.parquet", bytes);
    let inspection = iqleb_core::inspect(&path, None).unwrap();
    inspection
        .columns
        .into_iter()
        .map(|column| column.arrow_type)
        .collect()
}

fn sentence(refusal: String) -> String {
    refusal.split_once("isn't valid").unwrap().1.to_string()
}

fn zero_column_footer(column_orders: Thrift) -> Vec<u8> {
    let root = Thrift::Struct(vec![
        (4, Thrift::Binary(b"schema".to_vec())),
        (5, Thrift::I32(0)),
    ]);
    refooted(&zero_row_file(), |footer| {
        footer.set(SCHEMA, Thrift::List(12, vec![root]));
        footer.set(ROW_GROUPS, Thrift::List(0, Vec::new()));
        footer.set(COLUMN_ORDERS, column_orders);
    })
}

fn emptied(fields: &[i16]) -> Vec<u8> {
    refooted(&zero_row_file(), |footer| {
        for id in fields {
            footer.set(*id, Thrift::List(0, Vec::new()));
        }
    })
}

#[test]
fn empty_footer_lists_with_element_type_zero_read_as_zero_rows() {
    for fields in [
        &[ROW_GROUPS][..],
        &[KEY_VALUE_METADATA],
        &[ROW_GROUPS, KEY_VALUE_METADATA],
    ] {
        assert_eq!(csv_of(&emptied(fields)).unwrap(), "a,b\n", "{fields:?}");
    }
}

#[test]
fn an_empty_column_orders_list_with_element_type_zero_is_refused_like_one_with_a_struct_header() {
    let proper = refooted(&zero_row_file(), |footer| {
        footer.set(COLUMN_ORDERS, Thrift::List(12, Vec::new()));
    });
    assert_eq!(
        sentence(refusal_of(&emptied(&[COLUMN_ORDERS]))),
        sentence(refusal_of(&proper))
    );
}

#[test]
fn a_zero_column_footer_with_an_empty_column_orders_of_element_type_zero_is_refused_as_damaged() {
    let refusal = refusal_of(&zero_column_footer(Thrift::List(0, Vec::new())));
    assert!(refusal.contains("damaged"), "{refusal}");
}

#[test]
fn a_zero_column_footer_with_an_empty_column_orders_of_struct_type_is_not_a_damaged_footer() {
    let refusal = refusal_of(&zero_column_footer(Thrift::List(12, Vec::new())));
    assert!(!refusal.contains("damaged"), "{refusal}");
}

#[test]
fn everything_after_the_rewritten_header_is_kept() {
    let proper = arrow_zero_row_file();
    let rewritten = refooted(&proper, |footer| {
        footer.set(ROW_GROUPS, Thrift::List(0, Vec::new()));
    });
    let types = arrow_types(&proper);
    assert_eq!(types.len(), 2);
    assert_eq!(arrow_types(&rewritten), types);
    assert_eq!(csv_of(&rewritten).unwrap(), csv_of(&proper).unwrap());
}

#[test]
fn a_footer_field_that_is_not_a_list_is_not_rewritten_whatever_its_value_byte() {
    for id in [ROW_GROUPS, KEY_VALUE_METADATA] {
        let bytes = refooted(&zero_row_file(), |footer| footer.set(id, Thrift::I32(0)));
        let refusal = refusal_of(&bytes);
        assert!(refusal.contains("damaged"), "field {id}: {refusal}");
    }
}

#[test]
fn an_empty_schema_list_with_element_type_zero_is_refused_like_one_with_a_struct_header() {
    let proper = refooted(&zero_row_file(), |footer| {
        footer.set(SCHEMA, Thrift::List(12, Vec::new()));
    });
    let refusal = refusal_of(&emptied(&[SCHEMA]));
    assert!(refusal.contains("damaged"));
    assert_eq!(sentence(refusal), sentence(refusal_of(&proper)));
}

#[test]
fn a_non_empty_list_with_element_type_zero_is_still_refused() {
    for id in [ROW_GROUPS, KEY_VALUE_METADATA] {
        let list = Thrift::List(0, vec![Thrift::Struct(Vec::new())]);
        let bytes = refooted(&zero_row_file(), |footer| footer.set(id, list));
        assert!(refusal_of(&bytes).contains("damaged"), "field {id}");
    }
}
