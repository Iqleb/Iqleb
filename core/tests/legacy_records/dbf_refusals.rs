use super::support::*;
use crate::common::cut_file::assert_cut_is_seen;
use iqleb_core::CsvOptions;

fn plain_table() -> Vec<u8> {
    let fields = [field("A", b'C', 4, 0), field("B", b'N', 3, 0)];
    let rows = [
        record(0x20, &[pad(b"x", 4), right("1", 3)]),
        record(0x20, &[pad(b"y", 4), right("2", 3)]),
    ];
    table(0x03, 0x03, &fields, &rows)
}

fn refused(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "bad.dbf", bytes);
    refusal(&path, &CsvOptions::default())
}

#[test]
fn a_clean_table_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "ok.dbf", &plain_table());
    assert_eq!(dbf_csv(&path), "A,B\nx,1\ny,2\n");
}

#[test]
fn a_record_count_beyond_the_file_refuses() {
    let mut bytes = plain_table();
    bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let message = refused(&bytes);
    assert!(message.contains("truncated"), "{message}");
}

#[test]
fn a_record_length_beyond_the_file_refuses() {
    let mut bytes = plain_table();
    bytes[10..12].copy_from_slice(&u16::MAX.to_le_bytes());
    let message = refused(&bytes);
    assert!(message.contains("truncated"), "{message}");
}

#[test]
fn a_header_length_beyond_the_file_refuses() {
    let mut bytes = plain_table();
    bytes[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(refused(&bytes).contains("truncated"));
}

#[test]
fn every_truncation_of_a_table_refuses_or_converts_without_panicking() {
    let bytes = plain_table();
    let dir = tempfile::tempdir().unwrap();
    for cut in 0..bytes.len() {
        let path = write(dir.path(), "cut.dbf", &bytes[..cut]);
        let seen = to_csv(&path, &CsvOptions::default()).is_err();
        assert_cut_is_seen("dbf", &bytes, cut, seen);
    }
}

#[test]
fn an_unknown_version_refuses_by_name() {
    let mut bytes = plain_table();
    bytes[0] = 0x04;
    assert!(refused(&bytes).contains("0x04"));
}

#[test]
fn fields_wider_than_the_record_refuse() {
    let mut bytes = plain_table();
    bytes[10..12].copy_from_slice(&5u16.to_le_bytes());
    assert!(refused(&bytes).contains("bytes per record"));
}

#[test]
fn a_missing_field_terminator_refuses() {
    let mut bytes = plain_table();
    let terminator = 32 + 64;
    bytes[terminator] = 0x20;
    assert!(!refused(&bytes).is_empty());
}

#[test]
fn an_unsupported_field_type_refuses_by_name() {
    let fields = [field("PIC", b'G', 10, 0)];
    let bytes = table(0x03, 0x03, &fields, &[record(0x20, &[pad(b"", 10)])]);
    let message = refused(&bytes);
    assert!(
        message.contains("'PIC'") && message.contains("G"),
        "{message}"
    );
}

#[test]
fn a_bad_number_names_the_record_and_field() {
    let fields = [field("N", b'N', 4, 0)];
    let bytes = table(0x03, 0x03, &fields, &[record(0x20, &[b"12x4".to_vec()])]);
    let message = refused(&bytes);
    assert!(
        message.contains("record 1") && message.contains("'N'"),
        "{message}"
    );
}

#[test]
fn an_impossible_date_names_the_record_and_field() {
    let fields = [field("D", b'D', 8, 0)];
    let bytes = table(
        0x03,
        0x03,
        &fields,
        &[record(0x20, &[b"20230231".to_vec()])],
    );
    assert!(refused(&bytes).contains("not a YYYYMMDD date"));
}

#[test]
fn bytes_after_the_declared_records_refuse() {
    let mut bytes = plain_table();
    bytes.extend_from_slice(&[0u8; 9]);
    assert!(refused(&bytes).contains("more bytes"));
}

#[test]
fn a_bad_deletion_flag_refuses() {
    let fields = [field("A", b'C', 1, 0)];
    let bytes = table(0x03, 0x03, &fields, &[record(0x07, &[b"x".to_vec()])]);
    assert!(refused(&bytes).contains("deleted"));
}

#[test]
fn undefined_bytes_in_the_code_page_refuse() {
    let fields = [field("A", b'C', 1, 0)];
    let bytes = table(0x03, 0x03, &fields, &[record(0x20, &[vec![0x81]])]);
    assert!(refused(&bytes).contains("not defined"));
}

#[test]
fn a_bad_value_is_quoted_in_at_most_32_characters() {
    let fields = [field("N", b'N', 40, 0)];
    let bytes = table(0x03, 0x03, &fields, &[record(0x20, &[vec![b'x'; 40]])]);
    let message = refused(&bytes);
    assert!(
        message.contains(&format!("'{}'", "x".repeat(32))),
        "{message}"
    );
    assert!(!message.contains(&"x".repeat(33)), "{message}");
}

#[test]
fn a_table_without_fields_refuses() {
    let bytes = table(0x03, 0x03, &[], &[]);
    assert!(refused(&bytes).contains("declares no fields"));
}

#[test]
fn a_partly_asterisked_number_refuses() {
    for numeric in [
        field("N", b'N', 4, 0),
        field("N", b'N', 4, 2),
        field("N", b'F', 4, 0),
    ] {
        let bytes = table(0x03, 0x03, &[numeric], &[record(0x20, &[b"1***".to_vec()])]);
        let message = refused(&bytes);
        assert!(
            message.contains("record 1") && message.contains("'N'") && message.contains("1***"),
            "{message}"
        );
    }
}
