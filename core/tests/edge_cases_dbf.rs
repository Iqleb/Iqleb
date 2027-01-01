use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

fn table() -> Vec<u8> {
    let mut bytes = vec![0u8; 32];
    bytes[0] = 0x03;
    bytes[1..4].copy_from_slice(&[26, 1, 1]);
    bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
    bytes[8..10].copy_from_slice(&65u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&2u16.to_le_bytes());
    bytes[29] = 0x03;
    let mut column = [0u8; 32];
    column[0] = b'n';
    column[11] = b'C';
    column[16] = 1;
    bytes.extend_from_slice(&column);
    bytes.extend_from_slice(b"\r x\x1a");
    bytes
}

fn patched(at: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = table();
    bytes[at..at + value.len()].copy_from_slice(value);
    bytes
}

fn assert_refused(bytes: &[u8]) {
    refused("case.dbf", bytes, OutputFormat::Csv);
}

fn assert_convert_refused(bytes: &[u8]) {
    let outcome = run("case.dbf", bytes, OutputFormat::Csv);
    assert!(outcome.converted.is_err(), "{}", bytes.escape_ascii());
}

fn settles(bytes: &[u8]) {
    run("case.dbf", bytes, OutputFormat::Csv);
}

#[test]
fn a_whole_table_converts_one_row() {
    let outcome = run("case.dbf", &table(), OutputFormat::Csv);
    assert_eq!(outcome.converted.unwrap().rows, 1);
}

#[test]
fn every_truncation_before_the_last_record_byte_is_refused() {
    let whole = table();
    for length in 0..whole.len() - 1 {
        assert_convert_refused(&whole[..length]);
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 4] = [
        b"x",
        b"plain words in a table file\n",
        b"PK\x03\x04\x14\x00\x00\x00",
        &[0xFF; 128],
    ];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn impossible_record_counts_are_refused() {
    for count in [2, i32::MAX as u32, u32::MAX] {
        assert_convert_refused(&patched(4, &count.to_le_bytes()));
    }
}

#[test]
fn impossible_header_and_record_lengths_are_refused() {
    for length in [0u16, 1, 32, 33, u16::MAX] {
        assert_convert_refused(&patched(8, &length.to_le_bytes()));
    }
    for length in [0u16, 1, 3, u16::MAX] {
        assert_convert_refused(&patched(10, &length.to_le_bytes()));
    }
}

#[test]
fn damaged_column_descriptors_return_a_clean_result() {
    for kind in [
        0u8, b'?', b'M', b'N', b'F', b'D', b'L', b'I', b'B', b'@', b'+', 0xFF,
    ] {
        for width in [0u8, 1, 255] {
            let mut bytes = patched(32 + 11, &[kind]);
            bytes[32 + 16] = width;
            settles(&bytes);
        }
    }
    settles(&patched(32, &[0]));
    settles(&patched(32, &[0xFF; 11]));
    assert_convert_refused(&patched(64, b"x"));
}

#[test]
fn every_single_byte_damage_returns_a_clean_result() {
    for at in 0..table().len() {
        for value in [0x00, 0x1A, 0x80, 0xFF] {
            settles(&patched(at, &[value]));
        }
    }
}
