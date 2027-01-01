use super::super::decode_tolerated_footer;
use super::super::footer::MAGIC;
use std::fs::File;
use std::io::Write;

const ROW_GROUPS_LIST: u8 = 0x49;
const ROW_GROUPS_I32: u8 = 0x45;
const KEY_VALUE_LIST: u8 = 0x59;
const KEY_VALUE_I32: u8 = 0x55;
const COLUMN_ORDERS_LIST: u8 = 0x79;
const EMPTY_LIST_HEADER: u8 = 0x00;
const STOP: u8 = 0x00;

fn tolerated(field_header: u8) -> bool {
    let footer = [field_header, EMPTY_LIST_HEADER, STOP];
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("tolerated.parquet");
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&footer);
    bytes.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&MAGIC);
    File::create(&path).unwrap().write_all(&bytes).unwrap();
    decode_tolerated_footer(&mut File::open(&path).unwrap()).is_some()
}

#[test]
fn an_empty_row_group_list_of_element_type_zero_is_rewritten() {
    assert!(tolerated(ROW_GROUPS_LIST));
}

#[test]
fn an_empty_key_value_list_of_element_type_zero_is_rewritten() {
    assert!(tolerated(KEY_VALUE_LIST));
}

#[test]
fn a_row_group_field_that_is_not_a_list_is_not_rewritten() {
    assert!(!tolerated(ROW_GROUPS_I32));
}

#[test]
fn a_key_value_field_that_is_not_a_list_is_not_rewritten() {
    assert!(!tolerated(KEY_VALUE_I32));
}

#[test]
fn an_empty_column_orders_list_of_element_type_zero_is_not_rewritten() {
    assert!(!tolerated(COLUMN_ORDERS_LIST));
}
