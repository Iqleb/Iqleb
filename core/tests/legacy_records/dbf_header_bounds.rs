use super::support::*;
use iqleb_core::CsvOptions;

const MAX_FIELDS: usize = 2046;

fn plain_table() -> Vec<u8> {
    let fields = [field("A", b'C', 4, 0), field("B", b'N', 3, 0)];
    let rows = [record(0x20, &[pad(b"x", 4), right("1", 3)])];
    table(0x03, 0x03, &fields, &rows)
}

fn converted(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    dbf_csv(&write(dir.path(), "t.dbf", bytes))
}

fn refused(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    refusal(&write(dir.path(), "t.dbf", bytes), &CsvOptions::default())
}

fn wide_table(count: usize) -> Vec<u8> {
    let names: Vec<&'static str> = (0..count)
        .map(|n| &*Box::leak(format!("F{n}").into_boxed_str()))
        .collect();
    let fields: Vec<Field> = names.iter().map(|n| field(n, b'C', 1, 0)).collect();
    let cells: Vec<Vec<u8>> = names.iter().map(|_| b"x".to_vec()).collect();
    table(0x03, 0x03, &fields, &[record(0x20, &cells)])
}

#[test]
fn a_header_shorter_than_the_fixed_part_refuses() {
    let mut bytes = plain_table();
    bytes[8..10].copy_from_slice(&32u16.to_le_bytes());
    assert!(refused(&bytes).contains("the header declares 32 bytes"));
}

#[test]
fn a_table_that_ends_after_its_header_with_no_records_reads() {
    let fields = [field("A", b'C', 4, 0), field("B", b'N', 3, 0)];
    let mut bytes = table(0x03, 0x03, &fields, &[]);
    bytes.pop();
    assert_eq!(converted(&bytes), "A,B\n");
}

#[test]
fn a_table_without_the_end_marker_reads() {
    let mut bytes = plain_table();
    bytes.pop();
    assert_eq!(converted(&bytes), "A,B\nx,1\n");
}

#[test]
fn exactly_the_most_fields_read() {
    let csv = converted(&wide_table(MAX_FIELDS));
    assert_eq!(csv.lines().next().unwrap().split(',').count(), MAX_FIELDS);
}

#[test]
fn a_field_name_with_an_undefined_byte_is_reported_by_its_position() {
    let mut bytes = plain_table();
    bytes[32 + 32] = 0x81;
    assert!(refused(&bytes).contains("field 2 holds byte 0x81"));
}

#[test]
fn a_field_list_with_no_terminator_refuses_by_name() {
    let mut bytes = plain_table();
    bytes[8..10].copy_from_slice(&(32u16 + 64).to_le_bytes());
    assert!(refused(&bytes).contains("no terminator"));
}

#[test]
fn a_field_list_that_ends_inside_a_descriptor_refuses_by_name() {
    let mut bytes = plain_table();
    bytes[8..10].copy_from_slice(&(32u16 + 63).to_le_bytes());
    assert!(refused(&bytes).contains("ends inside a descriptor"));
}

#[test]
fn a_field_name_of_eleven_bytes_is_kept_whole() {
    let fields = [field("ABCDEFGHIJK", b'C', 1, 0)];
    let bytes = table(0x03, 0x03, &fields, &[record(0x20, &[b"x".to_vec()])]);
    assert_eq!(converted(&bytes), "ABCDEFGHIJK\nx\n");
}

#[test]
fn two_bytes_after_the_declared_records_refuse() {
    let mut bytes = plain_table();
    bytes.push(0x00);
    assert!(refused(&bytes).contains("more bytes"));
}

#[test]
fn a_record_length_of_zero_refuses_by_name() {
    let mut bytes = plain_table();
    bytes[10..12].copy_from_slice(&0u16.to_le_bytes());
    assert!(refused(&bytes).contains("record length is 0"));
}

#[test]
fn a_wrong_end_marker_refuses_by_its_value() {
    let mut bytes = plain_table();
    *bytes.last_mut().unwrap() = 0x00;
    assert!(refused(&bytes).contains("0x00, not the 0x1A end marker"));
}

#[test]
fn a_file_that_ends_inside_the_fixed_header_refuses_as_truncated() {
    let bytes = plain_table();
    let message = refused(&bytes[..31]);
    assert!(
        message.contains("the file is truncated or damaged"),
        "{message}"
    );
    assert!(
        message.contains("it ends inside the 32-byte header"),
        "{message}"
    );
}

fn clipper_wide_note() -> Vec<u8> {
    let fields = [field("NOTE", b'C', 44, 1), field("CITY", b'C', 10, 0)];
    let mut bytes = table(0x03, 0x03, &fields, &[]);
    bytes.pop();
    bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
    bytes[10..12].copy_from_slice(&311u16.to_le_bytes());
    bytes.extend(record(0x20, &[pad(&[b'x'; 50], 300), pad(b"Paris", 10)]));
    bytes.push(0x1A);
    bytes
}

#[test]
fn a_clipper_character_field_wider_than_255_bytes_reads_in_full() {
    let expected = format!("NOTE,CITY\n{},Paris\n", "x".repeat(50));
    assert_eq!(converted(&clipper_wide_note()), expected);
}

#[test]
fn fields_that_fall_short_of_the_record_length_refuse() {
    let mut bytes = plain_table();
    let last = bytes.len() - 1;
    bytes.insert(last, b' ');
    bytes[10..12].copy_from_slice(&9u16.to_le_bytes());
    assert!(
        refused(&bytes).contains("its fields need 8 bytes per record and the header declares 9")
    );
}
